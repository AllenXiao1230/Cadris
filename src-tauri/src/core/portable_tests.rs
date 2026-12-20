use super::{
    db::{index_photos_with_digests, open_manifest, read_decisions, read_indexed_photos, DbState},
    portable::{path_key, validate_changed},
    scan::migrate_renamed_decisions,
};
use crate::commands::sessions::{resume_review_session_impl, update_review_session_impl};
use rusqlite::Connection;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::Duration,
};

#[test]
fn ssd_writer_excludes_another_process_and_waits_for_detached_workers() {
    const CHILD: &str = "CADRIS_PORTABLE_LOCK_CHILD";
    if let Some(folder) = std::env::var_os(CHILD) {
        let root = Path::new(&folder);
        assert!(
            root.starts_with(std::env::temp_dir()) && root.join(".cadris/review.lock").is_file()
        );
        assert!(DbState::default().begin_scan(root).is_err());
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let db = DbState::default();
    let scan = db.begin_scan(root).unwrap();
    assert!(std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact","core::portable_tests::ssd_writer_excludes_another_process_and_waits_for_detached_workers"])
        .env(CHILD,root).status().unwrap().success());
    let job_root = root.to_owned();
    let worker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        scan.with_manifest(&job_root, |db, _| {
            db.execute_batch("CREATE TABLE finished(x)").unwrap();
            Ok(())
        })
        .unwrap();
        drop(scan);
    });
    db.close_library(root, || {
        assert!(db.task(root).is_err());
        Ok(())
    })
    .unwrap();
    worker.join().unwrap();
    assert!(db.task(root).is_err());
    assert!(DbState::default().begin_scan(root).is_ok());
}

#[test]
fn ssd_handoff_survives_drive_change_and_preserves_paused_session() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("drive-a");
    let new = tmp.path().join("drive-b");
    fs::create_dir(&old).unwrap();
    let db = DbState::default();
    let job = db.begin_scan(&old).unwrap();
    job.with_manifest(&old,|c,_|{
        c.execute_batch("INSERT INTO portable_photos VALUES('x.jpg','id-x',NULL);
        INSERT INTO decisions(relative_path,decision,rating,color_label,keywords_json,iptc_json,updated_at)
        VALUES('x.jpg','keep',5,'red','[\"test\"]','{\"city\":\"test\"}',1);").unwrap();
        Ok(())
    }).unwrap();
    let state =
        serde_json::json!({"version":1,"search":"x","sortBy":"rating-desc","stackMode":"burst"});
    let before = update_review_session_impl(
        &job,
        &old,
        None,
        Some("x.jpg".into()),
        Some("keep".into()),
        1,
        1,
        true,
        Some(state.clone()),
        Some("Desktop".into()),
    )
    .unwrap();
    drop(job);
    db.close_library(&old, || Ok(())).unwrap();
    fs::rename(&old, &new).unwrap();
    let second = DbState::default();
    let task = second.begin_scan(&new).unwrap();
    let after = resume_review_session_impl(&task, &new).unwrap().unwrap();
    assert_eq!(after.library_id, before.library_id);
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.photo_id.as_deref(), Some("id-x"));
    assert_eq!(after.workspace, Some(state));
    assert_eq!(after.device.as_deref(), Some("Desktop"));
    assert!(after.paused_at.is_some());
    let value = serde_json::to_value(after).unwrap();
    assert_eq!(value["activePath"], "x.jpg");
    assert_eq!(value["photoId"], "id-x");
    task.with_manifest(&new, |c, _| {
        let row: (String, i64, String, String, String) = c
            .query_row(
                "SELECT decision,rating,color_label,keywords_json,iptc_json FROM decisions",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "keep".into(),
                5,
                "red".into(),
                "[\"test\"]".into(),
                "{\"city\":\"test\"}".into()
            )
        );
        Ok(())
    })
    .unwrap();
    drop(task);
    second.close_library(&new, || Ok(())).unwrap();
}

#[test]
fn ssd_failed_close_does_not_release_writer_and_bad_session_rolls_back() {
    let tmp = tempfile::tempdir().unwrap();
    let db = DbState::default();
    let root = tmp.path();
    drop(db.begin_scan(root).unwrap());
    assert!(db.close_library(root, || Err("busy".into())).is_err());
    assert!(DbState::default().begin_scan(root).is_err());
    let job = db.task(root).unwrap();
    assert!(update_review_session_impl(
        &job,
        root,
        None,
        None,
        None,
        0,
        0,
        false,
        Some(serde_json::json!(42)),
        None
    )
    .is_err());
    assert!(resume_review_session_impl(&job, root).unwrap().is_none());
    drop(job);
    db.close_library(root, || Ok(())).unwrap();
}

#[test]
fn ssd_v15_backup_is_consistent_and_upgrade_is_repeatable() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    open_manifest(root).unwrap().execute_batch("DROP TRIGGER temp.queue_xmp_INSERT; DROP TRIGGER temp.queue_xmp_UPDATE; DROP TABLE portable_resume; DROP TABLE portable_library;
        DROP TABLE portable_photos; PRAGMA user_version=15;
        INSERT INTO decisions(relative_path,decision,rating,updated_at) VALUES('old.jpg','keep',4,1)").unwrap();
    for _ in 0..2 {
        let db = open_manifest(root).unwrap();
        assert_eq!(read_decisions(&db).unwrap()["old.jpg"].1, 4);
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            16
        );
    }
    let backups: Vec<_> = fs::read_dir(root.join(".cadris"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("before-v15-"))
        .collect();
    assert_eq!(backups.len(), 1);
    let original = Connection::open(backups[0].path()).unwrap();
    assert_eq!(
        original
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        15
    );
    assert_eq!(read_decisions(&original).unwrap()["old.jpg"].1, 4);
}

#[test]
fn ssd_same_sample_different_content_and_name_collisions_do_not_inherit_decisions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert_eq!(path_key("Cafe\u{301}.jpg"), path_key("CAFÉ.JPG"));
    let mut db = open_manifest(root).unwrap();
    let photo = crate::tests::test_photo(root, "old.jpg");
    let sample = HashMap::from([("old.jpg".into(), "same-sample".into())]);
    let hash = blake3::hash(b"one").to_hex().to_string();
    let other = blake3::hash(b"two").to_hex().to_string();
    index_photos_with_digests(
        &mut db,
        &[photo],
        &sample,
        &HashMap::new(),
        &HashMap::from([("old.jpg".into(), hash)]),
    )
    .unwrap();
    db.execute_batch("INSERT INTO decisions(relative_path,decision,rating,updated_at) VALUES('old.jpg','keep',3,1)").unwrap();
    assert!(validate_changed(&db, &HashMap::from([("old.jpg".into(), other.clone())])).is_err());
    let indexed = read_indexed_photos(&db).unwrap();
    let decisions = read_decisions(&db).unwrap();
    migrate_renamed_decisions(
        &mut db,
        &indexed,
        &HashSet::from(["new.jpg".into()]),
        &HashMap::from([("new.jpg".into(), "same-sample".into())]),
        &decisions,
        &HashMap::from([("new.jpg".into(), other)]),
    )
    .unwrap();
    assert_eq!(read_decisions(&db).unwrap(), decisions);
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM decision_migration_conflicts",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[test]
fn ssd_busy_checkpoint_keeps_the_library_open_until_retry() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let db = DbState::default();
    let task = db.begin_scan(root).unwrap();
    task.with_manifest(root, |c, _| {
        c.busy_timeout(Duration::from_millis(30)).unwrap();
        Ok(())
    })
    .unwrap();
    drop(task);
    let reader = Connection::open(root.join(".cadris/manifest.sqlite")).unwrap();
    reader
        .execute_batch("BEGIN; SELECT revision FROM portable_library;")
        .unwrap();
    assert!(db
        .close_library(root, || panic!("must not release the watcher on failure"))
        .is_err());
    assert!(db.task(root).is_ok());
    assert!(DbState::default().begin_scan(root).is_err());
    reader.execute_batch("ROLLBACK").unwrap();
    drop(reader);
    db.close_library(root, || Ok(())).unwrap();
    let reopened = open_manifest(root).unwrap();
    assert_eq!(
        reopened
            .query_row("SELECT revision FROM portable_library", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(!reopened
        .query_row("SELECT dirty FROM portable_library", [], |r| r
            .get::<_, bool>(0))
        .unwrap());
}

#[test]
fn ssd_unfinished_session_survives_an_unclean_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    {
        let db = DbState::default();
        let job = db.begin_scan(root).unwrap();
        update_review_session_impl(
            &job,
            root,
            None,
            Some("photo.jpg".into()),
            Some("all".into()),
            0,
            1,
            false,
            Some(serde_json::json!({"version":1})),
            None,
        )
        .unwrap();
        // Drop the process state without the normal checkpoint / close command.
    }
    let db = DbState::default();
    let task = db.begin_scan(root).unwrap();
    let session = resume_review_session_impl(&task, root).unwrap().unwrap();
    assert_eq!(session.active_path.as_deref(), Some("photo.jpg"));
    assert_eq!(session.revision, 0);
    drop(task);
    db.close_library(root, || Ok(())).unwrap();
}

#[test]
fn updater_waits_for_closed_library_and_excludes_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let db = DbState::default();
    let job = db.begin_scan(root).unwrap();
    assert!(db.begin_update().is_err());
    drop(job);
    db.close_library(root, || Ok(())).unwrap();
    let permit = db.begin_update().unwrap();
    assert!(db.begin_scan(root).is_err());
    drop(permit);
    assert!(db.begin_scan(root).is_ok());
}
