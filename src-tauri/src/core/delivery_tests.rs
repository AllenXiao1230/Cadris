use super::*;
use std::{fs, path::PathBuf};

fn library(root: &Path) -> DbState {
    fs::create_dir_all(root).unwrap();
    let db = DbState::default().begin_scan(root).unwrap();
    for name in ["a.jpg", "b.jpg"] {
        let path = root.join(name);
        image::RgbImage::from_pixel(64, 64, image::Rgb([name.as_bytes()[0], 0, 1]))
            .save(&path)
            .unwrap();
        db.with_manifest(root,|c,_|{
    c.execute("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at) VALUES(?1,?1,'jpg',1,1,1)",[name]).unwrap();
    c.execute("INSERT INTO portable_photos VALUES(?1,?1,?2)",params![name,file_blake3_hex(&path)?]).unwrap();Ok(())
   }).unwrap();
    }
    db
}

#[test]
fn retry_rebinds_drive_and_refuses_an_incomplete_or_altered_destination() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let dest = temp.path().join("dest");
    let db = library(&root);
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("a.jpg"), b"foreign").unwrap();
    let b = fs::read(root.join("b.jpg")).unwrap();
    fs::write(root.join("b.jpg"), b"changed").unwrap();
    let result = copy(
        &db,
        &root,
        CopyPicksRequest {
            destination: dest.to_string_lossy().into_owned(),
            relative_paths: vec!["a.jpg".into(), "b.jpg".into()],
            preserve_structure: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(
        (result.copied, result.failed.len(), result.renamed),
        (1, 1, 1)
    );
    let first = history(&db, &root).unwrap().remove(0);
    assert_eq!((first.groups, first.ready, first.issues.len()), (2, 1, 1));
    let id = first.id;
    fs::write(root.join("b.jpg"), &b).unwrap();
    drop(db);
    let moved = temp.path().join("ssd");
    fs::rename(&root, &moved).unwrap();
    let db = DbState::default().begin_scan(&moved).unwrap();
    assert!(retry(
        &db,
        &moved,
        id.clone(),
        temp.path().join("other").to_string_lossy().into_owned(),
        false,
        None
    )
    .is_err());
    let target = dest.join("a_2.jpg");
    let original = fs::read(&target).unwrap();
    fs::write(&target, b"changed").unwrap();
    let path = dest.to_string_lossy().into_owned();
    assert!(retry(&db, &moved, id.clone(), path.clone(), false, None).is_err());
    assert!(!dest.join("b.jpg").exists());
    fs::write(&target, &original).unwrap();
    retry(&db, &moved, id, path, false, None).unwrap();
    assert_eq!(fs::read(dest.join("a.jpg")).unwrap(), b"foreign");
    assert_eq!(fs::read(dest.join("b.jpg")).unwrap(), b);
    assert!(!dest.join("a_3.jpg").exists());
    let done = history(&db, &moved).unwrap().remove(0);
    assert_eq!(
        (done.state.as_str(), done.ready, done.attempts),
        ("done", 2, 4)
    );
    assert!(done.issues.is_empty());
    use crate::core::ingest::{
        history::{audit, Check},
        recovery::Store,
    };
    let store = Store::open(temp.path().join("history")).unwrap();
    let req = Check {
        id: done.id,
        role: "primary".into(),
        library: Some(moved.to_string_lossy().into_owned()),
        source: "original".into(),
        ..Default::default()
    };
    let run = |key: Option<&str>| {
        audit(
            &store,
            Some(&db),
            &req,
            key,
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .unwrap()
    };
    assert_eq!(run(None).verified, 2);
    fs::remove_file(dest.join("b.jpg")).unwrap();
    let preview = run(None);
    assert_eq!(run(Some(&preview.token)).repaired, 1);
    assert_eq!(fs::read(dest.join("b.jpg")).unwrap(), b);
}

#[test]
fn proof_interruption_rebuilds_corrupt_preview_and_reissue_is_independent() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let dest = temp.path().join("delivery").to_string_lossy().into_owned();
    let db = library(&root);
    let b = fs::read(root.join("b.jpg")).unwrap();
    fs::remove_file(root.join("b.jpg")).unwrap();
    assert!(proof(
        &db,
        &root,
        ProofingPackRequest {
            destination: dest.clone(),
            relative_paths: vec!["a.jpg".into(), "b.jpg".into()],
            title: "Proof".into(),
            watermark_text: "PROOF".into(),
            max_edge: 800,
            mode: "folder".into()
        }
    )
    .is_err());
    let batch = history(&db, &root).unwrap().remove(0);
    assert_eq!(batch.ready, 1);
    let dir = root.join(".cadris/delivery-previews");
    let saved = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    fs::write(&saved, b"not proof").unwrap();
    fs::write(root.join("b.jpg"), b).unwrap();
    let pending = Batch::start(
        &db,
        &root,
        dest.clone(),
        Source::Existing(batch.id.clone(), false),
    )
    .unwrap();
    assert!(db.delivery.start().is_err());
    let status = progress(&db, &root).unwrap();
    assert_eq!((status.total, status.ready, status.failed), (2, 1, 1));
    db.delivery.pause().unwrap();
    assert!(pending.proof().is_err());
    drop(pending);
    assert_eq!(history(&db, &root).unwrap()[0].state, "paused");
    drop(
        Batch::start(
            &db,
            &root,
            dest.clone(),
            Source::Existing(batch.id.clone(), false),
        )
        .unwrap(),
    );
    drop(db);
    let db = DbState::default().begin_scan(&root).unwrap();
    assert_eq!(history(&db, &root).unwrap()[0].state, "interrupted");
    retry(&db, &root, batch.id.clone(), dest.clone(), false, None).unwrap();
    let first = history(&db, &root).unwrap().remove(0);
    let output = PathBuf::from(first.output.unwrap());
    let html = fs::read_to_string(&output).unwrap();
    assert!(html.contains(&batch.id));
    assert!(image::open(output.parent().unwrap().join("images/0001.jpg")).is_ok());
    let fresh = retry(&db, &root, batch.id.clone(), dest, true, None).unwrap();
    assert_ne!(fresh, batch.id);
    assert_eq!(fs::read_to_string(&output).unwrap(), html);
    let list = history(&db, &root).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].state, "done");
    assert!(fs::read_to_string(list[0].output.as_ref().unwrap())
        .unwrap()
        .contains(&fresh));
}

#[test]
fn single_html_resume_never_overwrites_and_preserves_batch() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let db = library(&root);
    let dest = temp.path().join("old.html");
    fs::write(&dest, b"mine").unwrap();
    assert!(proof(
        &db,
        &root,
        ProofingPackRequest {
            destination: dest.to_string_lossy().into_owned(),
            relative_paths: vec!["a.jpg".into()],
            title: "Old".into(),
            watermark_text: "".into(),
            max_edge: 800,
            mode: "single-html".into()
        }
    )
    .is_err());
    let id = history(&db, &root).unwrap().remove(0).id;
    let new = temp.path().join("new.html");
    retry(
        &db,
        &root,
        id.clone(),
        new.to_string_lossy().into_owned(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(fs::read(dest).unwrap(), b"mine");
    assert!(fs::read_to_string(new).unwrap().contains(&id));
}
