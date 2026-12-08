use crate::{
    commands::{
        decisions::save_ratings_batch_impl,
        sessions::{merge_review_snapshot_impl, resolve_decision_migration_impl},
    },
    core::{
        assistance::SimilarityIndex,
        db::{
            index_photos, open_manifest, read_decisions, read_indexed_photos, search_index, DbState,
        },
        export::export_library_decisions,
        paths::{cache_directory, library_photo_path},
        protocol::{preview_source_for_token, register_preview_source, PreviewState},
        scan::migrate_renamed_decisions,
        sync::read_native_sync_status,
        thumbnails::{
            build_thumbnail, original_image_source, prune_thumbnail_cache_to_limit, thumbnail_path,
            touch_thumbnail_cache,
        },
        watcher::watchable_change,
    },
    models::{ExportRequest, Photo, ThumbnailVariant},
};
use notify::{event::ModifyKind, Event, EventKind};
use rusqlite::params;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

fn test_directory(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("cadris-{label}-{}", std::process::id()))
}

fn test_photo(directory: &Path, relative_path: &str) -> Photo {
    Photo {
        path: directory.join(relative_path).to_string_lossy().into(),
        relative_path: relative_path.into(),
        name: relative_path.into(),
        extension: relative_path
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase(),
        size: 42,
        modified_at: 1,
        camera: Some("FUJIFILM X-M5".into()),
        lens: Some("XF 23mmF2".into()),
        captured_at: None,
        exposure: None,
        aperture: None,
        iso: None,
        focal_length: None,
        exposure_compensation: None,
        dimensions: None,
        shooting: None,
        orientation: None,
        decision: "unreviewed".into(),
        rating: 0,
    }
}

#[test]
fn manifest_uses_wal_and_indexes_photo_search() {
    let directory = test_directory("manifest-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    let journal_mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
    let photo = test_photo(&directory, "RAF0001.raf");
    let fingerprints = HashMap::from([(photo.relative_path.clone(), "test-fingerprint".into())]);
    index_photos(&mut connection, &[photo], &fingerprints, &HashMap::new()).unwrap();
    assert_eq!(
        search_index(&connection, "Fujifilm 23mm").unwrap(),
        ["RAF0001.raf"]
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn watcher_ignores_cadris_state_and_reports_photo_data_changes() {
    let directory = test_directory("watch-test");
    let photo = directory.join("image.jpg");
    let state = directory.join(".cadris").join("manifest.sqlite");
    let event = Event {
        kind: EventKind::Modify(ModifyKind::Data(notify::event::DataChange::Any)),
        paths: vec![photo.clone(), state],
        attrs: Default::default(),
    };
    assert_eq!(watchable_change(&directory, &event), vec!["image.jpg"]);
    assert!(library_photo_path(&directory, "../outside.jpg").is_err());
}

#[cfg(unix)]
#[test]
fn library_photo_path_rejects_symlinks_outside_root() {
    use std::os::unix::fs::symlink;
    let directory = test_directory("symlink-test");
    let outside = test_directory("symlink-outside");
    let _ = fs::remove_dir_all(&directory);
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(&directory).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let secret = outside.join("secret.jpg");
    fs::write(&secret, b"secret").unwrap();
    symlink(&secret, directory.join("escape.jpg")).unwrap();
    assert!(library_photo_path(&directory, "escape.jpg").is_err());
    fs::remove_dir_all(&directory).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}

#[test]
fn thumbnail_cache_uses_native_preview_urls_and_reuses_files() {
    let directory = test_directory("thumbnail-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join("photo.png");
    image::RgbImage::from_pixel(2_000, 1_000, image::Rgb([45, 110, 180]))
        .save(&source)
        .unwrap();

    let first = build_thumbnail(
        &directory,
        "photo.png",
        ThumbnailVariant::Grid,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    let second = build_thumbnail(
        &directory,
        "photo.png",
        ThumbnailVariant::Grid,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    let detail = build_thumbnail(
        &directory,
        "photo.png",
        ThumbnailVariant::Detail,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(first, second);
    let grid_image = image::open(&first).unwrap();
    assert_eq!((grid_image.width(), grid_image.height()), (560, 280));
    let detail_image = image::open(&detail).unwrap();
    assert_eq!((detail_image.width(), detail_image.height()), (1_600, 800));
    let original_rendition = build_thumbnail(
        &directory,
        "photo.png",
        ThumbnailVariant::Original,
        "speed",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(Path::new(&original_rendition).extension().unwrap(), "png");
    let original_rendition_image = image::open(&original_rendition).unwrap();
    assert_eq!(
        (
            original_rendition_image.width(),
            original_rendition_image.height()
        ),
        (2_000, 1_000)
    );
    let tiff_source = directory.join("photo.tiff");
    image::RgbImage::from_pixel(2_400, 1_600, image::Rgb([220, 150, 75]))
        .save(&tiff_source)
        .unwrap();
    assert!(original_image_source(&directory, "photo.tiff")
        .unwrap()
        .is_none());
    let tiff_rendition = build_thumbnail(
        &directory,
        "photo.tiff",
        ThumbnailVariant::Original,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    let tiff_rendition_image = image::open(&tiff_rendition).unwrap();
    assert_eq!(
        (tiff_rendition_image.width(), tiff_rendition_image.height()),
        (2_400, 1_600)
    );
    let original = original_image_source(&directory, "photo.png")
        .unwrap()
        .unwrap();
    assert_eq!(original.path, source);
    let previews = PreviewState::default();
    let url_first = register_preview_source(&previews, original.clone()).unwrap();
    let url_second = register_preview_source(&previews, original).unwrap();
    assert!(!url_first.starts_with("data:"));
    assert_eq!(url_first, url_second);
    let token = url_first.rsplit('/').next().unwrap();
    assert_eq!(
        preview_source_for_token(&previews, token).unwrap().mime,
        "image/png"
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn thumbnail_path_uses_deterministic_blake3_hash() {
    let directory = test_directory("blake3-path");
    let a = thumbnail_path(
        &directory,
        "a.jpg",
        1024,
        999,
        ThumbnailVariant::Grid,
        "balanced",
    );
    let b = thumbnail_path(
        &directory,
        "a.jpg",
        1024,
        999,
        ThumbnailVariant::Grid,
        "balanced",
    );
    let c = thumbnail_path(
        &directory,
        "b.jpg",
        1024,
        999,
        ThumbnailVariant::Grid,
        "balanced",
    );
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(a.file_stem().unwrap().to_str().unwrap().len(), 32);
}

#[test]
fn index_updates_only_changed_paths_and_removes_absent_photos() {
    let directory = test_directory("incremental-index-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    let first = test_photo(&directory, "first.jpg");
    let second = test_photo(&directory, "second.jpg");
    let fingerprints = HashMap::from([
        (first.relative_path.clone(), "first".into()),
        (second.relative_path.clone(), "second".into()),
    ]);
    index_photos(
        &mut connection,
        &[first.clone(), second],
        &fingerprints,
        &HashMap::new(),
    )
    .unwrap();
    let existing = read_indexed_photos(&connection).unwrap();
    index_photos(&mut connection, &[first], &fingerprints, &existing).unwrap();
    assert_eq!(
        search_index(&connection, "second").unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(search_index(&connection, "first").unwrap(), ["first.jpg"]);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn renamed_photo_moves_its_saved_decision_when_identity_is_unambiguous() {
    let directory = test_directory("rename-decision-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    let old = test_photo(&directory, "before.jpg");
    let fingerprints = HashMap::from([(old.relative_path.clone(), "same-photo".into())]);
    index_photos(&mut connection, &[old], &fingerprints, &HashMap::new()).unwrap();
    connection
        .execute(
            "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES ('before.jpg', 'keep', 4, unixepoch())",
            [],
        )
        .unwrap();
    let indexed = read_indexed_photos(&connection).unwrap();
    let current_paths = HashSet::from(["after.jpg".to_string()]);
    let current_fingerprints = HashMap::from([("after.jpg".to_string(), "same-photo".to_string())]);
    let decisions = read_decisions(&connection).unwrap();
    migrate_renamed_decisions(
        &connection,
        &indexed,
        &current_paths,
        &current_fingerprints,
        &decisions,
    )
    .unwrap();
    assert_eq!(
        read_decisions(&connection).unwrap().get("after.jpg"),
        Some(&("keep".into(), 4))
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn thumbnail_cache_prunes_old_entries_without_removing_protected_or_temp_files() {
    let directory = test_directory("thumbnail-prune-test");
    let _ = fs::remove_dir_all(&directory);
    let cache = cache_directory(&directory);
    fs::create_dir_all(&cache).unwrap();
    let old = cache.join("old.jpg");
    let keep = cache.join("keep.jpg");
    let inflight = cache.join("inflight-1-0.tmp.jpg");
    fs::write(&old, vec![0; 32]).unwrap();
    fs::write(&keep, vec![1; 32]).unwrap();
    fs::write(&inflight, vec![2; 32]).unwrap();
    prune_thumbnail_cache_to_limit(&cache, 32, Some(&keep));
    assert!(keep.is_file());
    assert!(inflight.is_file());
    assert!(!old.exists());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn thumbnail_cache_keeps_the_most_recently_used_preview() {
    let directory = test_directory("thumbnail-lru-test");
    let _ = fs::remove_dir_all(&directory);
    let cache = cache_directory(&directory);
    fs::create_dir_all(&cache).unwrap();
    let recently_used = cache.join("recent.jpg");
    let stale = cache.join("stale.jpg");
    fs::write(&recently_used, vec![0; 32]).unwrap();
    fs::write(&stale, vec![1; 32]).unwrap();
    fs::File::open(&recently_used)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    touch_thumbnail_cache(&recently_used);
    prune_thumbnail_cache_to_limit(&cache, 32, None);
    assert!(recently_used.is_file());
    assert!(!stale.exists());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn ambiguous_renamed_photo_requires_an_explicit_resolution() {
    let directory = test_directory("rename-conflict-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    let old = test_photo(&directory, "before.jpg");
    let fingerprints = HashMap::from([(old.relative_path.clone(), "same-photo".into())]);
    index_photos(&mut connection, &[old], &fingerprints, &HashMap::new()).unwrap();
    connection
        .execute(
            "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES ('before.jpg', 'keep', 4, unixepoch())",
            [],
        )
        .unwrap();
    let indexed = read_indexed_photos(&connection).unwrap();
    let current_paths = HashSet::from(["after-a.jpg".to_string(), "after-b.jpg".to_string()]);
    let current_fingerprints = HashMap::from([
        ("after-a.jpg".to_string(), "same-photo".to_string()),
        ("after-b.jpg".to_string(), "same-photo".to_string()),
    ]);
    let decisions = read_decisions(&connection).unwrap();
    migrate_renamed_decisions(
        &connection,
        &indexed,
        &current_paths,
        &current_fingerprints,
        &decisions,
    )
    .unwrap();
    let candidates: String = connection
        .query_row(
            "SELECT candidate_paths_json FROM decision_migration_conflicts WHERE old_path = 'before.jpg'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&candidates).unwrap(),
        vec!["after-a.jpg", "after-b.jpg"]
    );
    assert_eq!(
        read_decisions(&connection).unwrap().get("before.jpg"),
        Some(&("keep".into(), 4))
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn explicit_migration_moves_a_decision_only_to_the_selected_candidate() {
    let directory = test_directory("resolve-rename-conflict-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("after.jpg"), b"after").unwrap();
    let connection = open_manifest(&directory).unwrap();
    connection
        .execute(
            "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES ('before.jpg', 'reject', 3, unixepoch())",
            [],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO decision_migration_conflicts(old_path, fingerprint, decision, rating, candidate_paths_json, detected_at)
             VALUES ('before.jpg', 'same-photo', 'reject', 3, '[\"after.jpg\"]', unixepoch())",
            [],
        )
        .unwrap();
    drop(connection);
    let db = DbState::default();
    resolve_decision_migration_impl(
        &db,
        &directory,
        "before.jpg",
        "apply",
        Some("after.jpg".into()),
    )
    .unwrap();
    let connection = open_manifest(&directory).unwrap();
    assert_eq!(
        read_decisions(&connection).unwrap().get("after.jpg"),
        Some(&("reject".into(), 3))
    );
    assert!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM decision_migration_conflicts",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap()
            == 0
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn batch_rating_update_commits_all_selected_photos_together() {
    let directory = test_directory("batch-rating-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("first.jpg"), b"first").unwrap();
    fs::write(directory.join("second.jpg"), b"second").unwrap();
    let db = DbState::default();
    save_ratings_batch_impl(
        &db,
        &directory,
        vec!["first.jpg".into(), "second.jpg".into()],
        5,
    )
    .unwrap();
    let connection = open_manifest(&directory).unwrap();
    let ratings = read_decisions(&connection).unwrap();
    assert_eq!(ratings.get("first.jpg"), Some(&("unreviewed".into(), 5)));
    assert_eq!(ratings.get("second.jpg"), Some(&("unreviewed".into(), 5)));
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn snapshot_merge_never_overwrites_a_newer_decision() {
    let directory = test_directory("snapshot-merge-newer-decision-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("photo.jpg"), b"photo").unwrap();
    let connection = open_manifest(&directory).unwrap();
    connection
        .execute(
            "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES ('photo.jpg', 'reject', 2, 200)",
            [],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO review_snapshots(id, label, created_at, state_json) VALUES ('snapshot', 'test', 100, ?1)",
            [r#"{"createdAt":100,"decisions":[{"relativePath":"photo.jpg","decision":"keep","rating":5}]}"#],
        )
        .unwrap();
    drop(connection);

    let db = DbState::default();
    let result = merge_review_snapshot_impl(&db, &directory, "snapshot").unwrap();
    assert_eq!(result.restored, 0);
    assert_eq!(result.skipped_newer, 1);
    let connection = open_manifest(&directory).unwrap();
    assert_eq!(
        read_decisions(&connection).unwrap().get("photo.jpg"),
        Some(&("reject".into(), 2))
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn xmp_export_uses_standard_xmp_label_and_deduplicates_pairs() {
    let directory = test_directory("xmp-export-test");
    let output = test_directory("xmp-export-out");
    let _ = fs::remove_dir_all(&directory);
    let _ = fs::remove_dir_all(&output);
    fs::create_dir_all(&directory).unwrap();
    fs::create_dir_all(&output).unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    let raw = test_photo(&directory, "frame.RAF");
    let jpg = test_photo(&directory, "frame.JPG");
    let fingerprints = HashMap::from([
        (raw.relative_path.clone(), "raw".into()),
        (jpg.relative_path.clone(), "jpg".into()),
    ]);
    index_photos(&mut connection, &[raw, jpg], &fingerprints, &HashMap::new()).unwrap();
    connection
        .execute(
            "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES ('frame.JPG', 'keep', 4, unixepoch())",
            [],
        )
        .unwrap();
    export_library_decisions(
        &connection,
        ExportRequest {
            format: "xmp".into(),
            destination: output.to_string_lossy().into(),
        },
    )
    .unwrap();
    let content = fs::read_to_string(output.join("Cadris XMP").join("frame.xmp")).unwrap();
    assert!(content.contains("xmp:Rating=\"4\""));
    assert!(content.contains("xmp:Label=\"Cadris Keep\""));
    fs::remove_dir_all(&directory).unwrap();
    fs::remove_dir_all(&output).unwrap();
}

#[test]
fn native_sync_status_reports_true_pending_count_beyond_100() {
    let directory = test_directory("sync-count-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let connection = open_manifest(&directory).unwrap();
    for index in 0..125 {
        connection
            .execute(
                "INSERT INTO native_sync_queue(relative_path, decision, queued_at) VALUES (?1, 'keep', ?2)",
                params![format!("img-{index:03}.jpg"), index as i64],
            )
            .unwrap();
    }
    let status = read_native_sync_status(&connection).unwrap();
    assert_eq!(status.pending, 125);
    assert_eq!(status.issues.len(), 100);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn similarity_index_matches_exhaustive_hamming_matching() {
    let mut entries = Vec::new();
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    for index in 0..256 {
        seed ^= seed << 7;
        seed ^= seed >> 9;
        seed ^= seed << 8;
        entries.push((format!("random-{index}.jpg"), (seed, 128.0, 200.0)));
    }
    entries.extend([
        (
            "duplicate-a.jpg".into(),
            (0x0123_4567_89ab_cdef, 128.0, 200.0),
        ),
        (
            "duplicate-b.jpg".into(),
            (0x0123_4567_89ab_cdef, 128.0, 200.0),
        ),
        ("near-a.jpg".into(), (0xffff_0000_0000_0000, 128.0, 200.0)),
        ("near-b.jpg".into(), (0xffff_0000_0000_001f, 128.0, 200.0)),
    ]);
    let index = SimilarityIndex::from_entries(&entries);
    for (entry_index, (relative_path, (hash, _, _))) in entries.iter().enumerate() {
        let expected = entries
            .iter()
            .enumerate()
            .any(|(other_index, (_, (other_hash, _, _)))| {
                entry_index != other_index && (*hash ^ *other_hash).count_ones() <= 7
            });
        let actual = index.similar_path(relative_path, *hash);
        assert_eq!(actual.is_some(), expected, "{relative_path}");
        if let Some(other_path) = actual {
            let other_hash = entries
                .iter()
                .find(|(path, _)| path == &other_path)
                .map(|(_, (other_hash, _, _))| *other_hash)
                .unwrap();
            assert_ne!(other_path, *relative_path);
            assert!((*hash ^ other_hash).count_ones() <= 7);
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn finder_sync_preserves_unmanaged_tags_and_replaces_cadris_decision() {
    use crate::core::sync::sync_native_decision;
    let directory = std::env::temp_dir().join(format!("cadris-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let file = directory.join("photo.jpg");
    fs::write(&file, b"test").unwrap();
    let existing = vec!["Client: Alice".to_string(), "Cadris: Reject\n6".to_string()];
    let mut bytes = Vec::new();
    plist::to_writer_binary(&mut bytes, &existing).unwrap();
    xattr::set(&file, "com.apple.metadata:_kMDItemUserTags", &bytes).unwrap();

    assert!(sync_native_decision(&file, "keep").unwrap());

    let stored = xattr::get(&file, "com.apple.metadata:_kMDItemUserTags")
        .unwrap()
        .unwrap();
    let tags: Vec<String> = plist::from_bytes(&stored).unwrap();
    assert!(tags.iter().any(|tag| tag == "Client: Alice"));
    assert!(tags.iter().any(|tag| tag == "Cadris: Keep\n2"));
    assert!(!tags.iter().any(|tag| tag.starts_with("Cadris: Reject")));
    fs::remove_dir_all(&directory).unwrap();
}
