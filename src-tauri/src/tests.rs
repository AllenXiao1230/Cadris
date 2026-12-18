use crate::{
    commands::{
        decisions::save_ratings_batch_impl,
        sessions::{merge_review_snapshot_impl, resolve_decision_migration_impl},
    },
    core::{
        ai::{AiState, AiTier},
        assistance::{analyze_library_assistance, SimilarityIndex},
        db::{
            index_photos, open_manifest, read_decisions, read_indexed_photos, search_index, DbState,
        },
        export::export_library_decisions,
        paths::{cache_directory, library_photo_path},
        protocol::{preview_source_for_token, register_preview_source, PreviewState},
        scan::migrate_renamed_decisions,
        sync::read_native_sync_status,
        thumbnails::{
            build_thumbnail, extract_embedded_jpeg_preview, original_image_source,
            prune_thumbnail_cache_to_limit, thumbnail_path, touch_thumbnail_cache,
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
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn test_directory(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("cadris-{label}-{}", std::process::id()))
}

/// Run this test alone to compare peak working set on a cold thumbnail cache.
#[test]
#[ignore = "decodes six 24 MP photos concurrently"]
fn cold_gallery_memory_probe() {
    let directory = test_directory("cold-gallery");
    fs::create_dir(&directory).unwrap();
    let names: Vec<_> = (0..6).map(|i| format!("{i}.jpg")).collect();
    image::RgbImage::new(6000, 4000)
        .save(directory.join(&names[0]))
        .unwrap();
    for name in &names[1..] {
        fs::copy(directory.join(&names[0]), directory.join(name)).unwrap();
    }
    let start = std::time::Instant::now();
    std::thread::scope(|scope| {
        for name in &names {
            let directory = &directory;
            scope.spawn(move || {
                let _slot = crate::core::thumbnails::acquire_thumbnail_slot();
                let path = build_thumbnail(
                    directory,
                    name,
                    ThumbnailVariant::Grid,
                    "balanced",
                    false,
                    None,
                )
                .unwrap()
                .unwrap();
                assert!(image::image_dimensions(path).is_ok());
            });
        }
    });
    eprintln!("cold gallery: {:?}", start.elapsed());
    fs::remove_dir_all(directory).unwrap();
}

pub(crate) fn test_photo(directory: &Path, relative_path: &str) -> Photo {
    Photo {
        photo_id: String::new(),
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
        color_space: None,
        af_points: Vec::new(),
        focus_mode: None,
        shutter_count: None,
        film_simulation: None,
        gps_lat: None,
        gps_lon: None,
        gps_place: None,
        decision: "unreviewed".into(),
        rating: 0,
        color_label: "none".into(),
        note: String::new(),
        keywords: Vec::new(),
        iptc: crate::models::PhotoIptc::default(),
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
    drop(connection);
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
fn refresh_replaces_only_the_failed_derivative_and_preserves_source() {
    use crate::core::thumbnails::build_thumbnail_with_refresh;
    let dir = test_directory("refresh-preview");
    fs::create_dir_all(&dir).unwrap();
    let source = dir.join("shot.png");
    image::RgbImage::new(120, 80).save(&source).unwrap();
    let original = fs::read(&source).unwrap();
    let build = |variant, refresh| {
        build_thumbnail_with_refresh(
            &dir, "shot.png", variant, "balanced", false, None, None, refresh,
        )
        .unwrap()
        .unwrap()
    };
    let grid = build(ThumbnailVariant::Grid, false);
    let detail = build(ThumbnailVariant::Detail, false);
    let detail_before = fs::read(&detail).unwrap();
    // Valid magic bytes but an unreadable image, as a WebView may encounter.
    let mut broken = vec![0_u8; 24];
    broken[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
    fs::write(&grid, &broken).unwrap();
    assert_eq!(build(ThumbnailVariant::Grid, false), grid);
    assert_eq!(fs::read(&grid).unwrap(), broken);
    assert_eq!(build(ThumbnailVariant::Grid, true), grid);
    assert_eq!(image::image_dimensions(grid).unwrap(), (120, 80));
    assert_eq!(fs::read(detail).unwrap(), detail_before);
    assert_eq!(fs::read(source).unwrap(), original);
    fs::remove_dir_all(dir).unwrap();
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
    assert_eq!(Path::new(&original_rendition).extension().unwrap(), "jpg");
    let original_rendition_image = image::open(&original_rendition).unwrap();
    assert_eq!(
        (
            original_rendition_image.width(),
            original_rendition_image.height()
        ),
        (2_000, 1_000)
    );
    let alpha_source = directory.join("alpha.png");
    image::RgbaImage::from_pixel(320, 200, image::Rgba([40, 140, 220, 128]))
        .save(&alpha_source)
        .unwrap();
    let alpha_rendition = build_thumbnail(
        &directory,
        "alpha.png",
        ThumbnailVariant::Original,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(Path::new(&alpha_rendition).extension().unwrap(), "png");
    let alpha_rendition_image = image::open(&alpha_rendition).unwrap().into_rgba8();
    assert_eq!(alpha_rendition_image.get_pixel(0, 0)[3], 128);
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
    assert_eq!(Path::new(&tiff_rendition).extension().unwrap(), "jpg");
    let tiff_rendition_image = image::open(&tiff_rendition).unwrap();
    assert_eq!(
        (tiff_rendition_image.width(), tiff_rendition_image.height()),
        (2_400, 1_600)
    );
    let original = original_image_source(&directory, "photo.png")
        .unwrap()
        .unwrap();
    assert_eq!(original.path, fs::canonicalize(&source).unwrap());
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
fn preview_eviction_keeps_live_tokens_and_discards_stale_urls() {
    use crate::core::protocol::{evict_preview_outside_root, evict_preview_paths};
    use crate::models::PreviewSource;

    let root = test_directory("eviction");
    let folder = root.join("album");
    fs::create_dir_all(&folder).unwrap();
    let state = PreviewState::default();
    let register = |path: &Path| {
        fs::write(path, b"preview").unwrap();
        let source = PreviewSource {
            path: path.to_owned(),
            mime: "image/jpeg",
        };
        let url = register_preview_source(&state, source).unwrap();
        url.rsplit('/').next().unwrap().to_owned()
    };
    let first = folder.join("a.jpg");
    let a = register(&first);
    let b = register(&folder.join("b.jpg"));
    let other = register(&root.join("other.jpg"));
    assert_eq!(register(&first), a);
    evict_preview_outside_root(&state, &folder);
    assert!(preview_source_for_token(&state, &other).is_none());
    assert!(preview_source_for_token(&state, &a).is_some());
    evict_preview_paths(
        &state,
        &[first.clone(), first.clone(), root.join("unknown.jpg")],
    );
    assert!(preview_source_for_token(&state, &a).is_none());
    assert_ne!(register(&first), a);
    assert_eq!(register(&folder.join("b.jpg")), b);
    fs::remove_dir_all(root).unwrap();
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
    drop(connection);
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
    let hash = blake3::hash(b"full photo").to_hex().to_string();
    connection
        .execute(
            "INSERT INTO portable_photos VALUES('before.jpg','first',?1)",
            [&hash],
        )
        .unwrap();
    let indexed = read_indexed_photos(&connection).unwrap();
    let current_paths = HashSet::from(["after.jpg".to_string()]);
    let current_fingerprints = HashMap::from([("after.jpg".to_string(), "same-photo".to_string())]);
    let decisions = read_decisions(&connection).unwrap();
    migrate_renamed_decisions(
        &mut connection,
        &indexed,
        &current_paths,
        &current_fingerprints,
        &decisions,
        &HashMap::from([("after.jpg".to_owned(), hash)]),
    )
    .unwrap();
    assert_eq!(
        read_decisions(&connection).unwrap().get("after.jpg"),
        Some(&("keep".into(), 4))
    );
    drop(connection);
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
    let stale_time = SystemTime::now()
        .checked_sub(Duration::from_secs(60))
        .unwrap_or(UNIX_EPOCH);
    let very_old_time = SystemTime::now()
        .checked_sub(Duration::from_secs(120))
        .unwrap_or(UNIX_EPOCH);
    fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(stale_time)
        .unwrap();
    fs::File::options()
        .write(true)
        .open(&recently_used)
        .unwrap()
        .set_modified(very_old_time)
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
        &mut connection,
        &indexed,
        &current_paths,
        &current_fingerprints,
        &decisions,
        &HashMap::new(),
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
    drop(connection);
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
    drop(connection);
    drop(db);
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
    drop(connection);
    drop(db);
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
    drop(connection);
    drop(db);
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
    drop(connection);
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
    drop(connection);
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

#[test]
fn embedded_raf_jpeg_preview_accelerates_raw_grid_thumbnails() {
    let directory = test_directory("raf-embedded-preview-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();

    let mut embedded_jpeg = Vec::new();
    let sample = image::RgbImage::from_pixel(1_200, 800, image::Rgb([30, 90, 160]));
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut embedded_jpeg, 80)
        .encode_image(&sample)
        .unwrap();

    let jpeg_offset = 128_u32;
    let jpeg_length = embedded_jpeg.len() as u32;
    let mut raf = vec![0u8; jpeg_offset as usize];
    raf[0..16].copy_from_slice(b"FUJIFILMCCD-RAW ");
    raf[84..88].copy_from_slice(&jpeg_offset.to_be_bytes());
    raf[88..92].copy_from_slice(&jpeg_length.to_be_bytes());
    raf.extend_from_slice(&embedded_jpeg);

    let raf_path = directory.join("sample.RAF");
    fs::write(&raf_path, &raf).unwrap();

    let extracted = extract_embedded_jpeg_preview(&raf_path, 320, Some(560)).unwrap();
    assert_eq!(extracted, embedded_jpeg);

    let thumbnail = build_thumbnail(
        &directory,
        "sample.RAF",
        ThumbnailVariant::Grid,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    let grid = image::open(&thumbnail).unwrap();
    assert_eq!((grid.width(), grid.height()), (560, 373));
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn embedded_tiff_raw_jpeg_preview_prefers_smallest_sufficient_preview() {
    let directory = test_directory("tiff-embedded-preview-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();

    let encode_jpeg = |width: u32, height: u32| {
        let mut bytes = Vec::new();
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([120, 80, 60]));
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
            .encode_image(&img)
            .unwrap();
        bytes
    };
    let medium_jpeg = encode_jpeg(800, 600);
    let large_jpeg = encode_jpeg(2_400, 1_600);

    // Build minimal little-endian TIFF with IFD0 (large JPEG) -> IFD1 (medium JPEG).
    let ifd0_offset = 8_u32;
    let ifd1_offset = ifd0_offset + 2 + 2 * 12 + 4;
    let large_offset = ifd1_offset + 2 + 2 * 12 + 4;
    let medium_offset = large_offset + large_jpeg.len() as u32;

    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42_u16.to_le_bytes());
    tiff.extend_from_slice(&ifd0_offset.to_le_bytes());
    // IFD0: 2 entries (0x0201 offset, 0x0202 length) + next IFD1
    tiff.extend_from_slice(&2_u16.to_le_bytes());
    tiff.extend_from_slice(&0x0201_u16.to_le_bytes());
    tiff.extend_from_slice(&4_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&large_offset.to_le_bytes());
    tiff.extend_from_slice(&0x0202_u16.to_le_bytes());
    tiff.extend_from_slice(&4_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&(large_jpeg.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&ifd1_offset.to_le_bytes());
    // IFD1: 2 entries (0x0201 offset, 0x0202 length) + next 0
    tiff.extend_from_slice(&2_u16.to_le_bytes());
    tiff.extend_from_slice(&0x0201_u16.to_le_bytes());
    tiff.extend_from_slice(&4_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&medium_offset.to_le_bytes());
    tiff.extend_from_slice(&0x0202_u16.to_le_bytes());
    tiff.extend_from_slice(&4_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&(medium_jpeg.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff.extend_from_slice(&large_jpeg);
    tiff.extend_from_slice(&medium_jpeg);

    let dng_path = directory.join("sample.ARW");
    fs::write(&dng_path, &tiff).unwrap();

    // Grid target (560px) should pick the 800x600 preview instead of decoding the 2400x1600 one.
    let grid_extracted = extract_embedded_jpeg_preview(&dng_path, 320, Some(560)).unwrap();
    assert_eq!(grid_extracted, medium_jpeg);

    // Detail target (1600px) should pick the 2400x1600 preview.
    let detail_extracted = extract_embedded_jpeg_preview(&dng_path, 900, Some(1600)).unwrap();
    assert_eq!(detail_extracted, large_jpeg);

    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn ai_assistance_distinguishes_sharp_and_blurry_frames_and_picks_best() {
    let directory = test_directory("ai-assistance-blur-best-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();

    // Generate a crisp structured scene and a heavily blurred copy of the same scene.
    let mut sharp = image::RgbImage::new(320, 240);
    for (x, y, pixel) in sharp.enumerate_pixels_mut() {
        let grid = ((x / 8) + (y / 8)) % 2 == 0;
        let tone = if grid { 210 } else { 45 };
        let accent = ((x * 255) / 320) as u8;
        *pixel = image::Rgb([tone, accent, 255 - accent / 2]);
    }
    let blurry = image::imageops::blur(&sharp, 10.0);

    sharp.save(directory.join("frame-sharp.jpg")).unwrap();
    blurry.save(directory.join("frame-blurry.jpg")).unwrap();

    let empty_models = test_directory("ai-empty-models");
    let _ = fs::remove_dir_all(&empty_models);
    let ai_state = AiState::new(empty_models.clone());
    assert!(!ai_state.status(AiTier::Standard).all_installed);
    assert_eq!(ai_state.status(AiTier::Standard).models.len(), 3);
    let pro_status = ai_state.status(AiTier::Pro);
    assert_eq!(pro_status.tier, "pro");
    assert_eq!(pro_status.models.len(), 3);
    assert!(!pro_status.pro_installed && !pro_status.standard_installed);
    assert!(pro_status.total_size_bytes > 170_000_000);
    assert_eq!(ai_state.model_signature(AiTier::Pro), "v1:local-vision");

    let results = analyze_library_assistance(
        &directory,
        vec!["frame-sharp.jpg".into(), "frame-blurry.jpg".into()],
        Some(&ai_state),
        AiTier::Standard,
        None,
        None,
    )
    .unwrap();
    assert_eq!(results.len(), 2);
    let sharp_res = results
        .iter()
        .find(|entry| entry.relative_path == "frame-sharp.jpg")
        .unwrap();
    let blurry_res = results
        .iter()
        .find(|entry| entry.relative_path == "frame-blurry.jpg")
        .unwrap();

    assert!(
        sharp_res.sharpness_score > blurry_res.sharpness_score + 25,
        "sharp={} blurry={}",
        sharp_res.sharpness_score,
        blurry_res.sharpness_score
    );
    assert!(!sharp_res.blur_hint);
    assert!(blurry_res.blur_hint);
    assert!(sharp_res.quality_score > blurry_res.quality_score);
    assert!(sharp_res.recommended_best);
    assert!(!blurry_res.recommended_best);

    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn onnx_models_run_end_to_end_when_present() {
    let Ok(models_dir) = std::env::var("CADRIS_TEST_ONNX_MODELS_DIR") else {
        return;
    };
    let directory = test_directory("ai-onnx-live-test");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();

    let mut sample = image::RgbImage::new(320, 240);
    for (x, y, pixel) in sample.enumerate_pixels_mut() {
        let grid = ((x / 8) + (y / 8)) % 2 == 0;
        let tone = if grid { 215 } else { 40 };
        *pixel = image::Rgb([tone, ((x * 255) / 320) as u8, ((y * 255) / 240) as u8]);
    }
    sample.save(directory.join("sample.jpg")).unwrap();

    let ai_state = AiState::new(PathBuf::from(&models_dir));
    assert!(ai_state.status(AiTier::Standard).all_installed);
    let loaded = ai_state
        .load_models(AiTier::Standard)
        .expect("models should load");
    assert_eq!(
        loaded.model_signature,
        "v1:nima-aesthetic+ultraface-320+ocec-blink"
    );
    assert!(
        loaded.eye_blink.is_some(),
        "expected OCEC blink model to load"
    );
    let eye_prob = loaded.predict_eye_patch_open_prob(&image::RgbImage::new(40, 24));
    assert!(
        eye_prob.is_some_and(|prob| (0.0..=1.0).contains(&prob)),
        "expected OCEC blink probability in 0..=1, got {eye_prob:?}"
    );
    let results = analyze_library_assistance(
        &directory,
        vec!["sample.jpg".into()],
        Some(&ai_state),
        AiTier::Standard,
        None,
        None,
    )
    .unwrap();
    assert_eq!(results.len(), 1);
    let entry = &results[0];
    assert!(
        entry.engine.starts_with("onnx-"),
        "expected onnx engine, got {}",
        entry.engine
    );
    assert!(
        entry.aesthetic_score.is_some(),
        "expected NIMA aesthetic score from ONNX model"
    );
    fs::remove_dir_all(&directory).unwrap();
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

#[test]
fn xmp_export_rejects_traversal_and_absolute_paths() {
    use crate::core::export::export_library_decisions;
    let directory = test_directory("export-xmp-traversal");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let connection = open_manifest(&directory).unwrap();
    connection
        .execute(
            "INSERT INTO library_photos(relative_path, name, extension, size, modified_at, indexed_at)
             VALUES ('../escape.jpg', 'escape.jpg', 'JPG', 100, 1, unixepoch())",
            [],
        )
        .unwrap();
    let out_dir = directory.join("out");
    fs::create_dir_all(&out_dir).unwrap();
    let result = export_library_decisions(
        &connection,
        ExportRequest {
            format: "xmp".into(),
            destination: out_dir.to_string_lossy().into_owned(),
        },
    );
    assert!(result.is_err());
    assert!(!out_dir.join("escape.xmp").exists());
    assert!(!directory.join("escape.xmp").exists());
    drop(connection);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn csv_export_neutralizes_formula_injection() {
    use crate::core::export::export_library_decisions;
    let directory = test_directory("export-csv-formula");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let connection = open_manifest(&directory).unwrap();
    connection
        .execute(
            "INSERT INTO library_photos(relative_path, name, extension, size, modified_at, camera, indexed_at)
             VALUES ('=CMD().jpg', '=CMD().jpg', 'JPG', 100, 1, '+SUM(A1:A2)', unixepoch())",
            [],
        )
        .unwrap();
    let csv_path = directory.join("out.csv");
    export_library_decisions(
        &connection,
        ExportRequest {
            format: "csv".into(),
            destination: csv_path.to_string_lossy().into_owned(),
        },
    )
    .unwrap();
    let content = fs::read_to_string(&csv_path).unwrap();
    assert!(content.contains("\"'=CMD().jpg\""));
    assert!(content.contains("\"'+SUM(A1:A2)\""));
    drop(connection);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn unresolved_migration_conflict_survives_second_scan() {
    let directory = test_directory("rename-conflict-second-scan");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    let old = test_photo(&directory, "before.jpg");
    let fp_initial = HashMap::from([(old.relative_path.clone(), "same-photo".into())]);
    index_photos(&mut connection, &[old], &fp_initial, &HashMap::new()).unwrap();
    connection
        .execute(
            "INSERT INTO decisions(relative_path, decision, rating, updated_at) VALUES ('before.jpg', 'keep', 5, unixepoch())",
            [],
        )
        .unwrap();

    // Scan 1: before.jpg replaced by ambiguous after-a.jpg and after-b.jpg.
    let a = test_photo(&directory, "after-a.jpg");
    let b = test_photo(&directory, "after-b.jpg");
    let indexed_1 = read_indexed_photos(&connection).unwrap();
    let current_paths = HashSet::from(["after-a.jpg".to_string(), "after-b.jpg".to_string()]);
    let fp_after = HashMap::from([
        ("after-a.jpg".to_string(), "same-photo".to_string()),
        ("after-b.jpg".to_string(), "same-photo".to_string()),
    ]);
    let decisions_1 = read_decisions(&connection).unwrap();
    migrate_renamed_decisions(
        &mut connection,
        &indexed_1,
        &current_paths,
        &fp_after,
        &decisions_1,
        &HashMap::new(),
    )
    .unwrap();
    index_photos(
        &mut connection,
        &[a.clone(), b.clone()],
        &fp_after,
        &indexed_1,
    )
    .unwrap();

    // Scan 2: before.jpg is no longer in library_photos, yet the conflict must survive!
    let indexed_2 = read_indexed_photos(&connection).unwrap();
    let decisions_2 = read_decisions(&connection).unwrap();
    let mut current_paths = current_paths;
    let mut fp_after = fp_after;
    for (name, fingerprint) in [
        ("after-c.jpg", "same-photo"),
        ("different.jpg", "unrelated"),
    ] {
        current_paths.insert(name.into());
        fp_after.insert(name.into(), fingerprint.into());
    }
    migrate_renamed_decisions(
        &mut connection,
        &indexed_2,
        &current_paths,
        &fp_after,
        &decisions_2,
        &HashMap::new(),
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
        ["after-a.jpg", "after-b.jpg", "after-c.jpg"]
    );
    drop(connection);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn paused_review_session_stays_latest_over_older_unpaused_session() {
    use crate::commands::sessions::{resume_review_session_impl, update_review_session_impl};
    let directory = test_directory("session-paused-order");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let db = DbState::default();

    let first = update_review_session_impl(
        &db,
        &directory,
        Some("session-old".into()),
        Some("one.jpg".into()),
        Some("all".into()),
        1,
        10,
        false,
        None,
        None,
    )
    .unwrap();
    assert!(first.paused_at.is_none());

    let second = update_review_session_impl(
        &db,
        &directory,
        Some("session-new".into()),
        Some("two.jpg".into()),
        Some("unreviewed".into()),
        4,
        10,
        true,
        None,
        None,
    )
    .unwrap();
    assert_eq!(second.id, "session-new");
    assert_eq!(second.active_filter.as_deref(), Some("unreviewed"));
    assert!(second.paused_at.is_some());

    let resumed = resume_review_session_impl(&db, &directory)
        .unwrap()
        .unwrap();
    assert_eq!(resumed.id, "session-new");
    assert_eq!(resumed.active_filter.as_deref(), Some("unreviewed"));
    assert!(resumed.paused_at.is_some());
    drop(db);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn resolve_library_folder_accepts_directory_or_contained_photo() {
    use crate::commands::library::resolve_library_folder_impl;
    let directory = test_directory("resolve-drop-folder");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let photo = directory.join("shot.jpg");
    fs::write(&photo, b"jpeg").unwrap();

    assert_eq!(
        resolve_library_folder_impl(&directory).unwrap(),
        directory.to_string_lossy()
    );
    assert_eq!(
        resolve_library_folder_impl(&photo).unwrap(),
        directory.to_string_lossy()
    );
    assert!(resolve_library_folder_impl(&directory.join("missing")).is_err());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn protocol_404_response_sets_no_store_cache_control() {
    use crate::core::protocol::read_preview_response;
    use tauri::http;
    let missing = read_preview_response(None, Some("tauri://localhost"));
    assert_eq!(missing.status(), http::StatusCode::NOT_FOUND);
    assert_eq!(
        missing
            .headers()
            .get(http::header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        missing
            .headers()
            .get(http::header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("tauri://localhost")
    );
    assert_eq!(
        missing
            .headers()
            .get(http::header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );

    let untrusted = read_preview_response(None, Some("https://evil.example"));
    assert_eq!(
        untrusted
            .headers()
            .get(http::header::ACCESS_CONTROL_ALLOW_ORIGIN),
        None
    );
}

#[test]
fn letterbox_mapping_preserves_portrait_aspect_and_rejects_nan() {
    use crate::core::ai::resize_rgb_letterbox;
    let portrait = image::RgbImage::new(200, 400);
    let (pixels, mapping) = resize_rgb_letterbox(&portrait, 320, 240, 127).unwrap();
    assert_eq!(pixels.len(), 320 * 240 * 3);
    assert_eq!(mapping.inner_h, 240.0);
    assert_eq!(mapping.inner_w, 120.0);
    assert_eq!(mapping.pad_x, 100.0);
    // Center of letterboxed image maps back to center of portrait.
    let (x1, y1, x2, y2) = mapping.map_box_to_source(0.5, 0.25, 0.5, 0.75).unwrap();
    assert!((x1 - 0.5).abs() < 0.02);
    assert!((y1 - 0.25).abs() < 0.02);
    assert!((x2 - 0.5).abs() < 0.02);
    assert!((y2 - 0.75).abs() < 0.02);
    assert!(mapping.map_box_to_source(f32::NAN, 0.1, 0.5, 0.5).is_none());
}

#[test]
fn native_sync_queue_skips_exhausted_failures_and_prioritizes_fresh_items() {
    use crate::core::sync::{flush_native_sync_queue, MAX_AUTO_SYNC_ATTEMPTS};
    let directory = test_directory("sync-hol-order");
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let fresh = directory.join("fresh.jpg");
    fs::write(&fresh, b"photo").unwrap();
    let mut connection = open_manifest(&directory).unwrap();
    connection
        .execute(
            "INSERT INTO native_sync_queue(relative_path, decision, queued_at, attempts, last_error)
             VALUES ('missing-old.jpg', 'keep', 1, ?1, 'missing')",
            [MAX_AUTO_SYNC_ATTEMPTS],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO native_sync_queue(relative_path, decision, queued_at, attempts, last_error)
             VALUES ('fresh.jpg', 'keep', 100, 0, NULL)",
            [],
        )
        .unwrap();

    let (synced, pending) = flush_native_sync_queue(&directory, &mut connection, 1).unwrap();
    if cfg!(target_os = "macos") {
        assert_eq!(synced, 1);
        assert_eq!(pending, 1);
    } else {
        assert_eq!(synced, 0);
    }
    drop(connection);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn copy_picks_skips_matching_files_and_suffixes_conflicts_without_touching_originals() {
    use crate::{core::copy_picks::copy_picks_impl, models::CopyPicksRequest};
    let root = test_directory("copy-picks-root");
    let dest = test_directory("copy-picks-dest");
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&dest);
    fs::create_dir_all(root.join("day1")).unwrap();
    fs::write(root.join("day1/a.jpg"), b"photo-alpha-bytes").unwrap();
    fs::write(root.join("day1/b.jpg"), b"photo-beta-bytes").unwrap();

    assert!(copy_picks_impl(
        &root,
        CopyPicksRequest {
            destination: root.join("sub-export").to_string_lossy().into(),
            relative_paths: vec!["day1/a.jpg".into()],
            preserve_structure: false,
        },
        None,
    )
    .is_err());

    let first = copy_picks_impl(
        &root,
        CopyPicksRequest {
            destination: dest.to_string_lossy().into(),
            relative_paths: vec!["day1/a.jpg".into(), "day1/b.jpg".into()],
            preserve_structure: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(first.copied, 2);
    assert_eq!(first.skipped, 0);
    assert_eq!(first.renamed, 0);
    assert!(first.failed.is_empty());

    let second = copy_picks_impl(
        &root,
        CopyPicksRequest {
            destination: dest.to_string_lossy().into(),
            relative_paths: vec!["day1/a.jpg".into(), "day1/b.jpg".into()],
            preserve_structure: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(second.copied, 0);
    assert_eq!(second.skipped, 2);
    assert_eq!(second.renamed, 0);

    fs::write(dest.join("a.jpg"), b"photo-omega-bytes").unwrap();
    fs::File::options()
        .write(true)
        .open(dest.join("a.jpg"))
        .unwrap()
        .set_modified(
            fs::metadata(root.join("day1/a.jpg"))
                .unwrap()
                .modified()
                .unwrap(),
        )
        .unwrap();
    let third = copy_picks_impl(
        &root,
        CopyPicksRequest {
            destination: dest.to_string_lossy().into(),
            relative_paths: vec!["day1/a.jpg".into()],
            preserve_structure: false,
        },
        None,
    )
    .unwrap();
    assert_eq!(third.copied, 1);
    assert_eq!(third.renamed, 1);
    assert_eq!(
        fs::read(dest.join("a_2.jpg")).unwrap(),
        b"photo-alpha-bytes"
    );
    assert_eq!(
        fs::read(root.join("day1/a.jpg")).unwrap(),
        b"photo-alpha-bytes"
    );

    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&dest).unwrap();
}

#[test]
fn unreadable_or_incomplete_existing_xmp_is_preserved() {
    use crate::core::export::{sync_inplace_xmp_sidecars, ExportRow};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.xmp");
    for data in [
        vec![0xff, 0xfe],
        vec![b' '; 2 * 1024 * 1024 + 1],
        b"<unknown/>".to_vec(),
        b"<rdf:RDF><rdf:Description/>".to_vec(),
        b"<rdf:RDF><rdf:Description></bad>".to_vec(),
    ] {
        fs::write(&path, &data).unwrap();
        let row = ExportRow {
            relative_path: "a.jpg".into(),
            name: "a.jpg".into(),
            extension: "jpg".into(),
            camera: None,
            lens: None,
            captured_at: None,
            decision: "keep".into(),
            rating: 4,
            color_label: "none".into(),
            note: String::new(),
            keywords: vec![],
            iptc: Default::default(),
        };
        let sync = sync_inplace_xmp_sidecars(dir.path(), vec![row], true).unwrap();
        assert_eq!((sync.written, sync.failed.len()), (0, 1));
        assert_eq!(fs::read(&path).unwrap(), data);
    }
}

#[test]
fn targeted_xmp_sync_reads_only_selected_paths_and_can_clear_metadata() {
    use crate::core::export::{read_export_rows, sync_inplace_xmp_sidecars};
    let root = test_directory("targeted-xmp");
    fs::create_dir_all(&root).unwrap();
    let mut conn = open_manifest(&root).unwrap();
    let paths = ["a.jpg", "b's.jpg", "c.jpg"];
    let photos = paths.map(|name| test_photo(&root, name));
    let fingerprints = paths
        .into_iter()
        .map(|p| (p.to_string(), p.to_string()))
        .collect();
    index_photos(&mut conn, &photos, &fingerprints, &HashMap::new()).unwrap();
    assert!(read_export_rows(&conn, Some(&[])).unwrap().is_empty());
    let selected = ["b's.jpg", "missing.jpg", "a.jpg", "a.jpg"].map(String::from);
    let rows = read_export_rows(&conn, Some(&selected)).unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["a.jpg", "b's.jpg"]
    );
    let sync = sync_inplace_xmp_sidecars(&root, rows, true).unwrap();
    assert_eq!(sync.written, 2);
    assert!(root.join("a.xmp").is_file());
    assert!(!root.join("c.xmp").exists());
    assert_eq!(read_export_rows(&conn, None).unwrap().len(), 3);
    drop(conn);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn inplace_xmp_merge_preserves_existing_develop_settings_and_imports_back() {
    use crate::core::export::{
        import_external_decisions_impl, merge_xmp_content, read_export_rows,
        sync_inplace_xmp_sidecars,
    };
    let existing = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="+0.50" xmp:Rating="1"><dc:subject><rdf:Bag><rdf:li>Portrait</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#;
    let merged = merge_xmp_content(Some(existing), "keep", 4, "blue", "眼神最自然 & 光線柔和");
    assert!(merged.contains("crs:Exposure2012=\"+0.50\""));
    assert!(merged.contains("<rdf:li>Portrait</rdf:li>"));
    assert!(merged.contains("xmp:Rating=\"4\""));
    assert!(merged.contains("xmp:Label=\"Blue\""));
    assert!(merged.contains("眼神最自然 &amp; 光線柔和"));

    let root = test_directory("xmp-roundtrip");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("shot.jpg"), b"img").unwrap();
    let mut conn = open_manifest(&root).unwrap();
    let photos = vec![test_photo(&root, "shot.jpg")];
    let fingerprints = HashMap::from([("shot.jpg".to_string(), "fp-shot".to_string())]);
    index_photos(&mut conn, &photos, &fingerprints, &HashMap::new()).unwrap();
    conn.execute(
        "INSERT INTO decisions(relative_path, decision, rating, color_label, note, updated_at)
         VALUES ('shot.jpg', 'keep', 5, 'purple', '封神構圖', unixepoch())",
        [],
    )
    .unwrap();
    let rows = read_export_rows(&conn, None).unwrap();
    let sync = sync_inplace_xmp_sidecars(&root, rows, false).unwrap();
    assert_eq!(sync.written, 1);
    assert!(root.join("shot.xmp").is_file());

    conn.execute("DELETE FROM decisions", []).unwrap();
    let imported = import_external_decisions_impl(&mut conn, &root, "xmp", None, true).unwrap();
    assert_eq!(imported.imported, 1);
    let extras = crate::core::db::read_decision_extras(&conn).unwrap();
    let shot_meta = extras.get("shot.jpg").expect("shot metadata");
    assert_eq!(shot_meta.color_label, "purple");
    assert_eq!(shot_meta.note, "封神構圖");
    assert_eq!(
        read_decisions(&conn).unwrap().get("shot.jpg").map(|d| d.1),
        Some(5)
    );

    drop(conn);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn color_labels_and_notes_persist_in_schema_v10() {
    use crate::commands::decisions::{save_color_labels_batch_impl, save_photo_note_impl};
    let root = test_directory("color-note-v10");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("p.jpg"), b"photo").unwrap();
    let db = DbState::default();
    save_color_labels_batch_impl(&db, &root, vec!["p.jpg".into()], "yellow").unwrap();
    save_photo_note_impl(&db, &root, "p.jpg", "  給客戶精修  ").unwrap();
    let extras = db
        .with_manifest(&root, |connection, _| {
            crate::core::db::read_decision_extras(connection)
        })
        .unwrap();
    let p_meta = extras.get("p.jpg").expect("p metadata");
    assert_eq!(p_meta.color_label, "yellow");
    assert_eq!(p_meta.note, "給客戶精修");
    drop(db);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn embedded_canon_cr3_prvw_extracts_fast_jpeg_preview() {
    let root = test_directory("cr3-prvw-extract");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let mut jpeg = Vec::new();
    let img = image::RgbImage::from_pixel(640, 420, image::Rgb([120, 160, 210]));
    image::DynamicImage::ImageRgb8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut jpeg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();

    let box_bytes = |kind: &[u8; 4], payload: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    };

    let mut prvw_payload = vec![0u8; 16];
    prvw_payload.extend_from_slice(&jpeg);
    let prvw_box = box_bytes(b"PRVW", &prvw_payload);

    let canon_meta_uuid: [u8; 16] = [
        0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x66,
        0x36,
    ];
    let mut uuid_payload = Vec::new();
    uuid_payload.extend_from_slice(&canon_meta_uuid);
    uuid_payload.extend_from_slice(&prvw_box);
    let uuid_box = box_bytes(b"uuid", &uuid_payload);
    let moov_box = box_bytes(b"moov", &uuid_box);

    let mut ftyp_payload = Vec::new();
    ftyp_payload.extend_from_slice(b"crx ");
    ftyp_payload.extend_from_slice(&1_u32.to_be_bytes());
    ftyp_payload.extend_from_slice(b"crx isom");
    let ftyp_box = box_bytes(b"ftyp", &ftyp_payload);

    let cr3_path = root.join("IMG_0001.CR3");
    let mut cr3_bytes = Vec::new();
    cr3_bytes.extend_from_slice(&ftyp_box);
    cr3_bytes.extend_from_slice(&moov_box);
    fs::write(&cr3_path, cr3_bytes).unwrap();

    let extracted = extract_embedded_jpeg_preview(&cr3_path, 320, Some(560)).unwrap();
    assert_eq!(extracted, jpeg);

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn ai_download_agent_uses_native_tls_and_fetches_models_when_enabled() {
    use crate::core::ai::build_download_agent;
    let agent = build_download_agent();
    if std::env::var("CADRIS_TEST_LIVE_DOWNLOAD").ok().as_deref() != Some("1") {
        return;
    }
    let response = agent
        .get("https://github.com/PINTO0309/OCEC/releases/download/onnx/ocec_m.onnx")
        .header("User-Agent", concat!("Cadris/", env!("CARGO_PKG_VERSION")))
        .call()
        .expect("ureq with NativeTls should download ocec_m.onnx over HTTPS");
    let mut reader = response.into_body().into_reader();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut bytes).unwrap();
    assert_eq!(bytes.len(), 1_693_332);
    assert_eq!(
        blake3::hash(&bytes).to_hex().as_str(),
        "5c56c4a533b78e6639f2f36379f6aec283315fb32db52687295839d6a9a9602b"
    );
}

#[test]
fn ai_assistance_cache_reuses_unchanged_frames_and_invalidates_on_change() {
    use crate::core::assistance::load_cached_library_assistance;
    use crate::core::db::read_ai_assistance_cache;

    let root = test_directory("ai-cache-sqlite");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let mut sharp = image::RgbImage::new(180, 140);
    for (x, y, px) in sharp.enumerate_pixels_mut() {
        let hi = ((x / 3) + (y / 3)) % 2 == 0;
        let v = if hi { 235 } else { 20 };
        *px = image::Rgb([v, v, v]);
    }
    let photo_path = root.join("shot.jpg");
    sharp.save(&photo_path).unwrap();

    let db = DbState::default();
    let metadata = fs::metadata(&photo_path).unwrap();
    let mut indexed_photo = test_photo(&root, "shot.jpg");
    indexed_photo.size = metadata.len();
    indexed_photo.modified_at = crate::core::paths::modified_at(&metadata);
    let mut fps = HashMap::new();
    fps.insert("shot.jpg".into(), "fp-1".into());
    db.with_manifest(&root, |connection, _| {
        index_photos(connection, &[indexed_photo], &fps, &HashMap::new())
    })
    .unwrap();

    let first = analyze_library_assistance(
        &root,
        vec!["shot.jpg".into()],
        None,
        AiTier::Standard,
        Some(&db),
        None,
    )
    .unwrap();
    assert_eq!(first.len(), 1);

    let cached_rows = db
        .with_manifest(&root, |connection, _| read_ai_assistance_cache(connection))
        .unwrap();
    assert_eq!(cached_rows.len(), 1);
    assert_eq!(
        cached_rows["shot.jpg"].quality_score,
        first[0].quality_score
    );

    // Mutate cached score in SQLite to prove second run + load_cached_library_assistance actually reuse SQLite cache.
    db.with_manifest(&root, |connection, _| {
        connection
            .execute(
                "UPDATE ai_assistance_cache SET quality_score = 91 WHERE relative_path = 'shot.jpg'",
                [],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .unwrap();

    let restored = load_cached_library_assistance(&root, &db, None, AiTier::Standard).unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].quality_score, 91);

    let reused = analyze_library_assistance(
        &root,
        vec!["shot.jpg".into()],
        None,
        AiTier::Standard,
        Some(&db),
        None,
    )
    .unwrap();
    assert_eq!(reused[0].quality_score, 91);

    // Modify photo bytes so size changes -> cache must invalidate and recompute real score.
    let blurry = image::RgbImage::from_pixel(120, 90, image::Rgb([128, 128, 128]));
    blurry.save(&photo_path).unwrap();
    let recomputed = analyze_library_assistance(
        &root,
        vec!["shot.jpg".into()],
        None,
        AiTier::Standard,
        Some(&db),
        None,
    )
    .unwrap();
    assert_ne!(recomputed[0].quality_score, 91);
    assert!(recomputed[0].blur_hint);

    drop(db);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn xmp_quick_xml_handles_single_quotes_child_elements_and_multiple_descriptions() {
    use crate::core::export::{merge_xmp_content, parse_xmp_metadata};

    let external_xmp = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x='adobe:ns:meta/'>
  <rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'>
    <rdf:Description rdf:about='' xmlns:xmp='http://ns.adobe.com/xap/1.0/' xmlns:crs='http://ns.adobe.com/camera-raw-settings/1.0/' crs:Exposure2012='+0.75'>
      <xmp:Rating>4</xmp:Rating>
      <xmp:Label>Blue</xmp:Label>
      <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
    </rdf:Description>
    <rdf:Description rdf:about='' xmlns:dc='http://purl.org/dc/elements/1.1/' xmp:Rating='2'>
      <dc:description><rdf:Alt><rdf:li xml:lang='x-default'>光影 &amp; 構圖佳</rdf:li></rdf:Alt></dc:description>
      <dc:subject><rdf:Bag><rdf:li>Portrait</rdf:li></rdf:Bag></dc:subject>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

    let (decision, rating, color_label, note) = parse_xmp_metadata(external_xmp);
    assert_eq!(decision, None);
    assert_eq!(rating, Some(2));
    assert_eq!(color_label.as_deref(), Some("blue"));
    assert_eq!(note.as_deref(), Some("光影 & 構圖佳"));

    let merged = merge_xmp_content(Some(external_xmp), "keep", 5, "purple", "客戶首選 <主圖>");
    // Preserves Adobe Camera Raw settings & secondary description subject tags.
    assert!(merged.contains("crs:Exposure2012=\"+0.75\""));
    assert!(merged.contains("<crs:ToneCurvePV2012>"));
    assert!(merged.contains("<rdf:li>Portrait</rdf:li>"));
    // Removes stale conflicting child <xmp:Rating> / <xmp:Label> elements.
    assert!(!merged.contains("<xmp:Rating>"));
    assert!(!merged.contains("<xmp:Label>"));

    let (_, parsed_rating, parsed_color, parsed_note) = parse_xmp_metadata(&merged);
    assert_eq!(parsed_rating, Some(5));
    assert_eq!(parsed_color.as_deref(), Some("purple"));
    assert_eq!(parsed_note.as_deref(), Some("客戶首選 <主圖>"));
}

#[test]
fn color_label_sync_enqueues_and_writes_combined_finder_tags() {
    use crate::commands::decisions::{save_color_labels_batch_impl, save_decisions_batch_impl};

    let root = test_directory("color-sync-queue");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let photo = root.join("frame.jpg");
    fs::write(&photo, b"jpeg-placeholder").unwrap();

    let db = DbState::default();
    save_decisions_batch_impl(&db, &root, vec!["frame.jpg".into()], "keep").unwrap();
    save_color_labels_batch_impl(&db, &root, vec!["frame.jpg".into()], "blue").unwrap();

    #[cfg(target_os = "macos")]
    {
        use crate::core::sync::read_native_finder_tags;

        let tags = read_native_finder_tags(&photo);
        assert!(
            tags.iter().any(|tag| tag.starts_with("Cadris: Keep")),
            "expected Cadris: Keep tag to be preserved, got {tags:?}"
        );
        assert!(
            tags.iter().any(|tag| tag.starts_with("Cadris: Blue")),
            "expected Cadris: Blue tag to be written, got {tags:?}"
        );
    }

    let status = db
        .with_manifest(&root, |connection, _| read_native_sync_status(connection))
        .unwrap();
    assert_eq!(status.pending, 0);

    drop(db);
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn macos_imageio_decodes_jpeg_and_png_thumbnails() {
    use crate::core::thumbnails::{
        create_macos_imageio_thumbnail, valid_thumbnail_cache, GeneratedFormat,
    };

    let root = test_directory("macos-imageio-test");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let source = root.join("source.png");
    let img = image::RgbImage::from_fn(800, 600, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 180])
    });
    img.save(&source).unwrap();

    let out_jpg = root.join("grid.jpg");
    assert_eq!(
        create_macos_imageio_thumbnail(&source, &out_jpg, ThumbnailVariant::Grid, "balanced"),
        Some(GeneratedFormat::Jpeg)
    );
    assert!(valid_thumbnail_cache(&out_jpg));
    let (w, h) = image::image_dimensions(&out_jpg).unwrap();
    assert_eq!(w.max(h), ThumbnailVariant::Grid.edge("balanced").unwrap());

    let out_orig_jpg = root.join("original.jpg");
    assert_eq!(
        create_macos_imageio_thumbnail(
            &source,
            &out_orig_jpg,
            ThumbnailVariant::Original,
            "balanced"
        ),
        Some(GeneratedFormat::Jpeg)
    );
    assert!(valid_thumbnail_cache(&out_orig_jpg));
    let (ow, oh) = image::image_dimensions(&out_orig_jpg).unwrap();
    assert_eq!((ow, oh), (800, 600));

    let alpha_source = root.join("alpha.png");
    let alpha_img = image::RgbaImage::from_pixel(320, 240, image::Rgba([40, 120, 200, 160]));
    alpha_img.save(&alpha_source).unwrap();
    let out_alpha_png = root.join("alpha-original.png");
    assert_eq!(
        create_macos_imageio_thumbnail(
            &alpha_source,
            &out_alpha_png,
            ThumbnailVariant::Original,
            "balanced"
        ),
        Some(GeneratedFormat::Png)
    );
    assert!(valid_thumbnail_cache(&out_alpha_png));

    fs::remove_dir_all(&root).unwrap();
}

#[cfg(target_os = "windows")]
#[test]
fn windows_wic_decodes_jpeg_png_and_exif_orientation() {
    use crate::core::thumbnails::{
        create_windows_wic_thumbnail, valid_thumbnail_cache, GeneratedFormat,
    };

    let root = test_directory("windows-wic-test");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let source_png = root.join("source.png");
    let img = image::RgbaImage::from_fn(800, 600, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, 180, 220])
    });
    img.save(&source_png).unwrap();

    let out_jpg = root.join("grid.jpg");
    assert_eq!(
        create_windows_wic_thumbnail(&source_png, &out_jpg, ThumbnailVariant::Grid, "balanced")
            .unwrap(),
        Some(GeneratedFormat::Jpeg)
    );
    assert!(valid_thumbnail_cache(&out_jpg));
    let (w, h) = image::image_dimensions(&out_jpg).unwrap();
    assert_eq!(w.max(h), ThumbnailVariant::Grid.edge("balanced").unwrap());

    let out_png = root.join("original.png");
    assert_eq!(
        create_windows_wic_thumbnail(
            &source_png,
            &out_png,
            ThumbnailVariant::Original,
            "balanced"
        )
        .unwrap(),
        Some(GeneratedFormat::Png)
    );
    assert!(valid_thumbnail_cache(&out_png));
    let (ow, oh) = image::image_dimensions(&out_png).unwrap();
    assert_eq!((ow, oh), (800, 600));

    // Verify EXIF Orientation = 6 (90° CW) rotates 800x600 into 600x800 via WIC metadata query.
    let base_jpg = root.join("base.jpg");
    image::DynamicImage::ImageRgba8(img)
        .to_rgb8()
        .save(&base_jpg)
        .unwrap();
    let raw_jpg = fs::read(&base_jpg).unwrap();
    assert_eq!(&raw_jpg[..2], &[0xFF, 0xD8]);
    let exif_app1: [u8; 36] = [
        0xFF, 0xE1, 0x00, 0x22, // APP1 marker + length (34 bytes)
        b'E', b'x', b'i', b'f', 0x00, 0x00, // Exif header
        b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, // TIFF LE header, IFD0 @ 8
        0x01, 0x00, // 1 IFD entry
        0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00,
        0x00, // Orientation = 6
        0x00, 0x00, 0x00, 0x00, // next IFD = 0
    ];
    let mut rotated_bytes = Vec::with_capacity(raw_jpg.len() + exif_app1.len());
    rotated_bytes.extend_from_slice(&raw_jpg[..2]);
    rotated_bytes.extend_from_slice(&exif_app1);
    rotated_bytes.extend_from_slice(&raw_jpg[2..]);
    let rotated_jpg = root.join("rotated.jpg");
    fs::write(&rotated_jpg, rotated_bytes).unwrap();

    let out_rotated = root.join("rotated-original.jpg");
    assert_eq!(
        create_windows_wic_thumbnail(
            &rotated_jpg,
            &out_rotated,
            ThumbnailVariant::Original,
            "balanced"
        )
        .unwrap(),
        Some(GeneratedFormat::Jpeg)
    );
    assert!(valid_thumbnail_cache(&out_rotated));
    let (rw, rh) = image::image_dimensions(&out_rotated).unwrap();
    assert_eq!((rw, rh), (600, 800));

    let corrupt = root.join("corrupt.heic");
    fs::write(&corrupt, b"not an image").unwrap();
    let out_corrupt = root.join("corrupt.jpg");
    assert_eq!(
        create_windows_wic_thumbnail(&corrupt, &out_corrupt, ThumbnailVariant::Grid, "balanced")
            .unwrap(),
        None
    );

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn semver_update_comparison_and_url_validation() {
    use crate::core::updater::{is_newer_version, validate_release_url};

    assert!(is_newer_version("0.4.0", "1.0.0"));
    assert!(is_newer_version("0.4.0", "v0.4.1"));
    assert!(is_newer_version("0.4.0-rc.1", "0.4.0"));
    assert!(!is_newer_version("0.4.0", "0.4.0"));
    assert!(!is_newer_version("1.0.0", "0.9.9"));
    assert!(!is_newer_version("0.4.0", "0.4.0-rc.2"));

    assert!(
        validate_release_url("https://github.com/AllenXiao1230/Cadris/releases/tag/v1.0.0").is_ok()
    );
    assert!(validate_release_url("https://evil.example.com/Cadris").is_err());
    assert!(
        validate_release_url("https://github.com/AllenXiao1230/Cadris/releases\n--evil").is_err()
    );
    assert!(validate_release_url(
        "https://github.com/AllenXiao1230/Cadris/../../attacker/repo/releases"
    )
    .is_err());
    assert!(
        validate_release_url("https://github.com/AllenXiao1230/Cadris/releases?a=1&calc.exe")
            .is_err()
    );
    assert!(
        validate_release_url("https://github.com/AllenXiao1230/Cadris/releases|whoami").is_err()
    );
    assert!(validate_release_url("https://github.com/AllenXiao1230/Cadris/releases#frag").is_err());
}

#[test]
fn security_hardening_regression_checks() {
    use crate::{
        commands::tools::{export_report_file_impl, validate_external_editor},
        core::{export::csv_cell, semantic::SemanticState},
    };

    // CSV formula neutralization must cover leading whitespace and newlines.
    assert_eq!(csv_cell("=SUM(A1)"), "\"'=SUM(A1)\"");
    assert_eq!(
        csv_cell("  =HYPERLINK(\"x\")"),
        "\"'  =HYPERLINK(\"\"x\"\")\""
    );
    assert_eq!(csv_cell("\n+cmd"), "\"'\n+cmd\"");
    assert_eq!(csv_cell("\t@evil"), "\"'\t@evil\"");
    assert_eq!(csv_cell("normal text"), "\"normal text\"");

    // External editor path validation rejects relative paths and control characters.
    assert!(validate_external_editor("relative/editor.exe").is_err());
    assert!(validate_external_editor("/usr/bin/open\0evil").is_err());

    // Report export rejects traversal and oversized payloads, succeeds cleanly for valid .md.
    let dir = test_directory("security-report-export");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let traversal = dir.join("..").join("escape.md");
    assert!(export_report_file_impl(&traversal.to_string_lossy(), "ok").is_err());
    let bad_ext = dir.join("report.exe");
    assert!(export_report_file_impl(&bad_ext.to_string_lossy(), "ok").is_err());
    let valid = dir.join("report.md");
    export_report_file_impl(&valid.to_string_lossy(), "# Cadris Report\n").unwrap();
    assert_eq!(fs::read_to_string(&valid).unwrap(), "# Cadris Report\n");
    fs::remove_dir_all(&dir).unwrap();

    // Semantic model loader rejects missing/tampered models via BLAKE3 verification.
    let model_dir = test_directory("security-semantic-integrity");
    let _ = fs::remove_dir_all(&model_dir);
    fs::create_dir_all(&model_dir).unwrap();
    let state = SemanticState::new(model_dir.clone());
    assert!(state.load_models().is_err());
    fs::remove_dir_all(&model_dir).unwrap();
}

#[test]
fn icc_profile_is_preserved_in_thumbnails_and_color_space_detected() {
    use crate::core::color::{
        detect_color_space_from_head, normalize_color_space_name, parse_icc_description,
    };
    use image::{ImageDecoder, ImageEncoder};

    // Build a minimal valid ICC v2 profile with `desc` tag = "Display P3"
    let desc_text = b"Display P3\0";
    let tag_data_offset: u32 = 132 + 12;
    let tag_data_size: u32 = 12 + desc_text.len() as u32;
    let total_size = (tag_data_offset + tag_data_size) as usize;
    let mut icc = vec![0_u8; total_size];
    icc[0..4].copy_from_slice(&(total_size as u32).to_be_bytes());
    icc[36..40].copy_from_slice(b"acsp");
    icc[128..132].copy_from_slice(&1_u32.to_be_bytes());
    icc[132..136].copy_from_slice(b"desc");
    icc[136..140].copy_from_slice(&tag_data_offset.to_be_bytes());
    icc[140..144].copy_from_slice(&tag_data_size.to_be_bytes());
    let off = tag_data_offset as usize;
    icc[off..off + 4].copy_from_slice(b"desc");
    icc[off + 8..off + 12].copy_from_slice(&(desc_text.len() as u32).to_be_bytes());
    icc[off + 12..off + 12 + desc_text.len()].copy_from_slice(desc_text);

    assert_eq!(parse_icc_description(&icc).as_deref(), Some("Display P3"));
    assert_eq!(
        normalize_color_space_name("Adobe RGB (1998)").as_deref(),
        Some("Adobe RGB")
    );
    assert_eq!(
        normalize_color_space_name("sRGB IEC61966-2.1").as_deref(),
        Some("sRGB")
    );

    let root = test_directory("icc-preserve-test");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    // Save a wide-gamut Display P3 JPEG using image::JpegEncoder::set_icc_profile
    let source_jpg = root.join("wide-gamut.jpg");
    let img = image::RgbImage::from_fn(640, 480, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 220])
    });
    {
        let file = fs::File::create(&source_jpg).unwrap();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(file, 90);
        enc.set_icc_profile(icc.clone()).unwrap();
        enc.encode_image(&image::DynamicImage::ImageRgb8(img))
            .unwrap();
    }

    let head = fs::read(&source_jpg).unwrap();
    assert_eq!(
        detect_color_space_from_head(&head, None).as_deref(),
        Some("Display P3")
    );

    // Build Grid JPEG thumbnail and verify the ICC profile survives intact
    let grid_thumb = build_thumbnail(
        &root,
        "wide-gamut.jpg",
        ThumbnailVariant::Grid,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    let mut grid_dec = image::ImageReader::open(&grid_thumb)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    let grid_icc = grid_dec.icc_profile().unwrap().unwrap();
    assert_eq!(grid_icc, icc);

    // Build Original PNG thumbnail from a PNG with Display P3 ICC profile and verify preservation
    let source_png = root.join("wide-gamut.png");
    {
        let file = fs::File::create(&source_png).unwrap();
        let mut enc = image::codecs::png::PngEncoder::new(file);
        enc.set_icc_profile(icc.clone()).unwrap();
        let raw = image::RgbImage::from_pixel(320, 240, image::Rgb([240, 80, 40]));
        enc.write_image(raw.as_raw(), 320, 240, image::ExtendedColorType::Rgb8)
            .unwrap();
    }
    let orig_thumb = build_thumbnail(
        &root,
        "wide-gamut.png",
        ThumbnailVariant::Original,
        "balanced",
        false,
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(Path::new(&orig_thumb).extension().unwrap(), "jpg");
    let mut orig_dec = image::ImageReader::open(&orig_thumb)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    let orig_icc = orig_dec.icc_profile().unwrap().unwrap();
    assert_eq!(orig_icc, icc);

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn semantic_f16_cache_and_visual_clustering_schema_v13() {
    use crate::core::{
        db::{
            count_legacy_semantic_embeddings, count_semantic_embeddings, load_semantic_embeddings,
            semantic_file_versions, upsert_semantic_embeddings, visit_semantic_embeddings,
            CachedSemanticEmbedding,
        },
        semantic::{dot_product, rank_embeddings, LibraryVectorIndex, SEMANTIC_MODEL_SIGNATURE},
    };

    let root = test_directory("semantic-cache-test");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let mut conn = open_manifest(&root).unwrap();
    let v1 = vec![0.6_f32, 0.8_f32, 0.0_f32];
    let v2 = vec![0.58_f32, 0.8146_f32, 0.0_f32];
    let v3 = vec![0.0_f32, 0.0_f32, 1.0_f32];
    upsert_semantic_embeddings(
        &mut conn,
        &[
            CachedSemanticEmbedding {
                relative_path: "sunset_a.jpg".into(),
                size: 1234,
                modified_at: 5678,
                model_signature: SEMANTIC_MODEL_SIGNATURE.into(),
                embedding: v1.clone(),
            },
            CachedSemanticEmbedding {
                relative_path: "sunset_b.jpg".into(),
                size: 2345,
                modified_at: 6789,
                model_signature: SEMANTIC_MODEL_SIGNATURE.into(),
                embedding: v2.clone(),
            },
            CachedSemanticEmbedding {
                relative_path: "night.jpg".into(),
                size: 4321,
                modified_at: 8765,
                model_signature: SEMANTIC_MODEL_SIGNATURE.into(),
                embedding: v3.clone(),
            },
            CachedSemanticEmbedding {
                relative_path: "legacy.jpg".into(),
                size: 999,
                modified_at: 111,
                model_signature: "clip-vit-b32-int8-v1".into(),
                embedding: vec![0.5_f32; 512],
            },
        ],
    )
    .unwrap();

    assert_eq!(
        count_semantic_embeddings(&conn, SEMANTIC_MODEL_SIGNATURE).unwrap(),
        3
    );
    assert_eq!(
        count_legacy_semantic_embeddings(&conn, SEMANTIC_MODEL_SIGNATURE).unwrap(),
        1
    );
    let blob_len: i64 = conn
        .query_row(
            "SELECT length(embedding) FROM ai_semantic_embeddings WHERE relative_path = 'sunset_a.jpg'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        blob_len, 6,
        "embeddings must be stored compactly as f16 (2 bytes/dim)"
    );

    let mut loaded = HashMap::new();
    visit_semantic_embeddings(&conn, SEMANTIC_MODEL_SIGNATURE, 3, |path, values| {
        loaded.insert(path, values.to_vec());
    })
    .unwrap();
    let versions = semantic_file_versions(&conn, SEMANTIC_MODEL_SIGNATURE, 3).unwrap();
    assert_eq!(versions["sunset_a.jpg"], (1234, 5678));
    assert!(semantic_file_versions(&conn, "other", 3)
        .unwrap()
        .is_empty());
    assert!(rank_embeddings(&conn, &[1.0], 1).unwrap().is_empty());
    let best = rank_embeddings(&conn, &[0.6, 0.8, 0.0], 1).unwrap();
    assert_eq!(best.len(), 1);
    assert_eq!(best[0].relative_path, "sunset_a.jpg");
    assert_eq!(loaded.len(), 3);
    assert!((dot_product(&loaded["sunset_a.jpg"], &v1) - 1.0).abs() < 1e-3);
    assert!(dot_product(&loaded["night.jpg"], &v1).abs() < 1e-3);

    let (paths, matrix) = load_semantic_embeddings(&conn, SEMANTIC_MODEL_SIGNATURE, 3).unwrap();
    let vec_index = LibraryVectorIndex::from_rows(root.clone(), 3, paths, matrix);
    let similar = vec_index.find_similar("sunset_a.jpg", 10, 0.8).unwrap();
    assert_eq!(similar.len(), 1);
    assert_eq!(similar[0].relative_path, "sunset_b.jpg");

    let clusters = vec_index.cluster_by_threshold(0.95);
    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0].paths, vec!["sunset_a.jpg", "sunset_b.jpg"]);

    drop(conn);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn siglip2_semantic_models_run_end_to_end_when_present() {
    use crate::core::{
        ai::file_blake3_hex,
        semantic::{
            cluster_library_visual_similarity, find_similar_library_photos,
            index_library_semantics, search_library_semantics, SemanticState,
        },
    };

    let Ok(models_dir) = std::env::var("CADRIS_TEST_SEMANTIC_MODELS_DIR") else {
        return;
    };
    let models_path = PathBuf::from(&models_dir);
    for fname in [
        "siglip2_base_p16_224_vision_int8.onnx",
        "siglip2_base_p16_224_text_int8.onnx",
        "siglip2_tokenizer.json",
    ] {
        let h = file_blake3_hex(&models_path.join(fname)).unwrap();
        eprintln!("SIGLIP2_BLAKE3 {fname} = {h}");
    }

    let state = SemanticState::new(models_path);
    assert!(state.status().all_installed);

    let root = test_directory("siglip2-live-test");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let sunset = image::RgbImage::from_fn(256, 256, |x, y| {
        if y < 140 {
            let dx = x as i32 - 128;
            let dy = y as i32 - 90;
            if dx * dx + dy * dy < 32 * 32 {
                image::Rgb([255, 245, 190])
            } else {
                image::Rgb([245, (120 + y / 2).min(210) as u8, 45])
            }
        } else {
            image::Rgb([190, 90, 45])
        }
    });
    let sunset_alt = image::RgbImage::from_fn(256, 256, |x, y| {
        if y < 144 {
            let dx = x as i32 - 132;
            let dy = y as i32 - 92;
            if dx * dx + dy * dy < 30 * 30 {
                image::Rgb([255, 240, 185])
            } else {
                image::Rgb([240, (118 + y / 2).min(208) as u8, 42])
            }
        } else {
            image::Rgb([185, 88, 42])
        }
    });
    let forest = image::RgbImage::from_fn(256, 256, |x, y| {
        let green = (70 + ((x * 7 + y * 13) % 90)) as u8;
        image::Rgb([20, green, 25])
    });
    sunset.save(root.join("sunset_a.jpg")).unwrap();
    sunset_alt.save(root.join("sunset_b.jpg")).unwrap();
    forest.save(root.join("forest.jpg")).unwrap();

    let db = DbState::default();
    let res = index_library_semantics(
        &root,
        vec![
            "sunset_a.jpg".into(),
            "sunset_b.jpg".into(),
            "forest.jpg".into(),
        ],
        &state,
        &db,
        None,
    )
    .unwrap();
    assert_eq!(res.indexed_count, 3);
    assert_eq!(res.newly_computed, 3);

    // Re-running must reuse SQLite cache with 0 newly computed embeddings
    let res2 = index_library_semantics(
        &root,
        vec![
            "sunset_a.jpg".into(),
            "sunset_b.jpg".into(),
            "forest.jpg".into(),
        ],
        &state,
        &db,
        None,
    )
    .unwrap();
    assert_eq!(res2.newly_computed, 0);

    let sunset_zh = search_library_semantics(&root, "夕陽", 10, &state, &db).unwrap();
    eprintln!(
        "SIGLIP2 zh sunset: {:?}",
        sunset_zh
            .iter()
            .map(|m| (&m.relative_path, m.score))
            .collect::<Vec<_>>()
    );
    assert!(!sunset_zh.is_empty());
    assert!(sunset_zh[0].relative_path.starts_with("sunset_"));

    let forest_en = search_library_semantics(&root, "green forest trees", 10, &state, &db).unwrap();
    eprintln!(
        "SIGLIP2 en forest: {:?}",
        forest_en
            .iter()
            .map(|m| (&m.relative_path, m.score))
            .collect::<Vec<_>>()
    );
    assert!(!forest_en.is_empty());
    assert_eq!(forest_en[0].relative_path, "forest.jpg");

    let sim =
        find_similar_library_photos(&root, "sunset_a.jpg", 5, Some(0.5), &state, &db).unwrap();
    eprintln!(
        "SIGLIP2 find_similar sunset_a: {:?}",
        sim.iter()
            .map(|m| (&m.relative_path, m.score))
            .collect::<Vec<_>>()
    );
    assert_eq!(sim[0].relative_path, "sunset_b.jpg");

    let clusters = cluster_library_visual_similarity(&root, 0.85, &state, &db).unwrap();
    eprintln!("SIGLIP2 clusters @0.85: {:?}", clusters);
    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0].paths, vec!["sunset_a.jpg", "sunset_b.jpg"]);

    // Verify A3 shared single-decode pipeline computes both assistance and SigLIP 2 embeddings in one pass
    let shared_root = test_directory("siglip2-shared-decode-test");
    let _ = fs::remove_dir_all(&shared_root);
    fs::create_dir_all(&shared_root).unwrap();
    sunset.save(shared_root.join("a.jpg")).unwrap();
    forest.save(shared_root.join("b.jpg")).unwrap();
    let shared_db = DbState::default();
    let assistance = crate::core::assistance::analyze_library_assistance_with_semantic(
        &shared_root,
        vec!["a.jpg".into(), "b.jpg".into()],
        None,
        AiTier::Standard,
        Some(&state),
        true,
        None,
        Some(&shared_db),
        None,
    )
    .unwrap();
    assert_eq!(assistance.len(), 2);
    assert_eq!(
        crate::core::semantic::library_semantic_index_count(&shared_root, &shared_db).unwrap(),
        2
    );
    drop(shared_db);
    fs::remove_dir_all(&shared_root).unwrap();

    drop(db);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn ai_tier_parsing_and_scrfd_landmark_mapping_drive_eye_focus_point() {
    use crate::core::{
        ai::resize_rgb_letterbox, ai::FaceBox, assistance::single_face_sharpness_score,
    };

    assert_eq!(AiTier::parse(Some("pro")), AiTier::Pro);
    assert_eq!(AiTier::parse(Some(" PRO ")), AiTier::Pro);
    assert_eq!(AiTier::parse(Some("standard")), AiTier::Standard);
    assert_eq!(AiTier::parse(Some("bogus")), AiTier::Standard);
    assert_eq!(AiTier::parse(None), AiTier::Standard);

    // Landscape source letterboxed into 640x640 maps landmarks back to the same normalized point.
    let landscape = image::RgbImage::new(800, 400);
    let (_, mapping) = resize_rgb_letterbox(&landscape, 640, 640, 0).unwrap();
    assert_eq!(mapping.pad_y, 160.0);
    let (x, y) = mapping.map_point_to_source(0.25, 0.5).unwrap();
    assert!((x - 0.25).abs() < 0.01 && (y - 0.5).abs() < 0.01);
    assert!(mapping.map_point_to_source(f32::NAN, 0.5).is_none());

    // Right eye crisp, left eye blurred: focus point must snap to the sharp (near) eye.
    let (w, h) = (320_usize, 240_usize);
    let mut luma = vec![128.0_f32; w * h];
    for y in 90..130 {
        for x in 180..220 {
            luma[y * w + x] = if (x / 2 + y / 2) % 2 == 0 {
                240.0
            } else {
                15.0
            };
        }
    }
    let face = FaceBox {
        x1: 0.25,
        y1: 0.25,
        x2: 0.75,
        y2: 0.85,
        score: 0.9,
        left_eye: Some((120.0 / 320.0, 110.0 / 240.0)),
        right_eye: Some((200.0 / 320.0, 110.0 / 240.0)),
        landmarks: None,
    };
    let (score, eye) = single_face_sharpness_score(&luma, w, h, face);
    let eye = eye.expect("landmark faces return a focus eye");
    assert!((eye.0 - 200.0 / 320.0).abs() < 1e-4, "eye={eye:?}");
    assert!(score.unwrap() > 40.0);

    let no_landmarks = FaceBox {
        left_eye: None,
        right_eye: None,
        ..face
    };
    let (fallback_score, fallback_eye) = single_face_sharpness_score(&luma, w, h, no_landmarks);
    assert!(fallback_score.is_some());
    assert!(fallback_eye.is_none());
}

#[test]
fn pro_onnx_models_run_end_to_end_when_present() {
    use crate::core::ai::{file_blake3_hex, AestheticKind, FaceDetectorKind};
    use std::time::Instant;

    let Ok(models_dir) = std::env::var("CADRIS_TEST_PRO_MODELS_DIR") else {
        return;
    };
    let source = PathBuf::from(&models_dir);
    for (fname, expected) in [
        (
            "clipiqa_model.onnx",
            "e25f6f1fbbdfe8668cde1cf731d9caf8cdd04b2b20abd19f39924d106c94efaf",
        ),
        (
            "clipiqa_model.onnx.data",
            "49462ccb27d7ee5df2e151dd50ddc97a3cac998497d5aa5644468b91eb357753",
        ),
        (
            "scrfd_10g.onnx",
            "fa3e5d8c62722a7b7122dc185245236589dcf0b3b5c9c5561cc742ce356fba56",
        ),
        (
            "ocec_l.onnx",
            "219c1ac0bf7a7476bad286d9add316f31d45b706a410161a4e6c3d1a2db727c0",
        ),
    ] {
        assert_eq!(file_blake3_hex(&source.join(fname)).unwrap(), expected);
    }

    // Lay out an app models dir with only the Pro pack installed under `pro/`.
    let models_root = test_directory("ai-pro-models");
    let _ = fs::remove_dir_all(&models_root);
    fs::create_dir_all(models_root.join("pro")).unwrap();
    for fname in [
        "clipiqa_model.onnx",
        "clipiqa_model.onnx.data",
        "scrfd_10g.onnx",
        "ocec_l.onnx",
    ] {
        let target = models_root.join("pro").join(fname);
        if fs::hard_link(source.join(fname), &target).is_err() {
            fs::copy(source.join(fname), &target).unwrap();
        }
    }

    let ai_state = AiState::new(models_root.clone());
    let status = ai_state.status(AiTier::Pro);
    assert!(status.all_installed && status.pro_installed && !status.standard_installed);
    assert_eq!(
        ai_state.model_signature(AiTier::Pro),
        "v2:pro:clipiqa-plus+scrfd-10g+ocec-l-blink"
    );
    assert_eq!(
        ai_state.model_signature(AiTier::Standard),
        "v1:local-vision"
    );

    let started = Instant::now();
    let loaded = ai_state
        .load_models(AiTier::Pro)
        .expect("pro models should load");
    eprintln!(
        "pro load: {:?} engine={}",
        started.elapsed(),
        loaded.engine_id
    );
    assert!(matches!(
        loaded.aesthetic,
        Some((AestheticKind::ClipIqa, _))
    ));
    assert!(matches!(
        loaded.face_detector,
        Some((FaceDetectorKind::Scrfd, _))
    ));
    assert!(loaded.eye_blink.is_some());

    // CLIP-IQA+ must rank a crisp, rich scene above blurred + noisy copies.
    let mut sharp = image::RgbImage::new(512, 384);
    for (x, y, pixel) in sharp.enumerate_pixels_mut() {
        let grid = ((x / 12) + (y / 12)) % 2 == 0;
        let tone = if grid { 220 } else { 40 };
        *pixel = image::Rgb([tone, ((x * 255) / 512) as u8, ((y * 255) / 384) as u8]);
    }
    let blurry = image::imageops::blur(&sharp, 8.0);
    let mut noisy = blurry.clone();
    let mut seed = 12345_u32;
    for pixel in noisy.pixels_mut() {
        for channel in pixel.0.iter_mut() {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let delta = ((seed >> 16) % 90) as i32 - 45;
            *channel = (*channel as i32 + delta).clamp(0, 255) as u8;
        }
    }
    let started = Instant::now();
    let sharp_q = loaded.predict_clip_iqa_raw(&sharp).unwrap();
    eprintln!("clipiqa latency: {:?}", started.elapsed());
    let blurry_q = loaded.predict_clip_iqa_raw(&blurry).unwrap();
    let noisy_q = loaded.predict_clip_iqa_raw(&noisy).unwrap();

    let faces_path = std::env::var("CADRIS_TEST_FACE_IMAGE").ok();
    let photo_q = faces_path.as_ref().and_then(|path| {
        let rgb = image::open(path).ok()?.to_rgb8();
        loaded.predict_clip_iqa_raw(&rgb)
    });
    eprintln!(
        "clipiqa sharp={sharp_q:.4} blurry={blurry_q:.4} noisy={noisy_q:.4} photo={photo_q:?}"
    );
    assert!(sharp_q > blurry_q, "sharp={sharp_q} blurry={blurry_q}");
    assert!(blurry_q > noisy_q || sharp_q > noisy_q);
    // Optional clear frontal portrait with open eyes: OCEC-L on SCRFD landmark crops must say "open".
    if let Ok(portrait) = std::env::var("CADRIS_TEST_PORTRAIT_IMAGE") {
        let rgb = image::open(&portrait).unwrap().to_rgb8();
        let faces = loaded.detect_faces(&rgb);
        assert!(!faces.is_empty(), "scrfd should find the portrait face");
        let prob = loaded.predict_face_eye_open_prob(&rgb, faces[0]).unwrap();
        eprintln!("portrait eye_open={prob:.3}");
        assert!(prob > 0.6, "open-eye portrait scored {prob}");
    }
    if let Some(photo_q) = photo_q {
        assert!(photo_q > blurry_q, "photo={photo_q} blurry={blurry_q}");
    }

    if let Some(path) = faces_path {
        let full = image::open(&path).unwrap().to_rgb8();
        // Match production analysis resolution (512px long edge).
        let rgb = image::imageops::resize(&full, 512, 354, image::imageops::FilterType::Triangle);
        let started = Instant::now();
        let faces = loaded.detect_faces(&rgb);
        eprintln!(
            "scrfd latency: {:?} faces={}",
            started.elapsed(),
            faces.len()
        );
        assert!(faces.len() >= 5, "expected >=5 faces, got {}", faces.len());
        for face in &faces {
            let (lx, ly) = face.left_eye.expect("scrfd provides left eye");
            let (rx, ry) = face.right_eye.expect("scrfd provides right eye");
            assert!(lx >= face.x1 && lx <= face.x2 && ly >= face.y1 && ly <= face.y2);
            assert!(rx >= face.x1 && rx <= face.x2 && ry >= face.y1 && ry <= face.y2);
            assert!(
                ly < (face.y1 + face.y2) / 2.0 + 0.02,
                "eyes in upper half: {face:?}"
            );
            let prob = loaded.predict_face_eye_open_prob(&rgb, *face);
            eprintln!(
                "face x={:.2}-{:.2} y={:.2}-{:.2} score={:.2} eye_open={prob:?}",
                face.x1, face.x2, face.y1, face.y2, face.score
            );
            assert!(prob.is_none_or(|p| (0.0..=1.0).contains(&p)));
        }

        // Full pipeline with SQLite cache: Pro signature separates from Standard.
        let library = test_directory("ai-pro-library");
        let _ = fs::remove_dir_all(&library);
        fs::create_dir_all(&library).unwrap();
        fs::copy(&path, library.join("group.jpg")).unwrap();
        let results = analyze_library_assistance(
            &library,
            vec!["group.jpg".into()],
            Some(&ai_state),
            AiTier::Pro,
            None,
            None,
        )
        .unwrap();
        let entry = &results[0];
        eprintln!(
            "pipeline quality={} aesthetic={:?} faces={} summary={:?}",
            entry.quality_score, entry.aesthetic_score, entry.face_count, entry.summary
        );
        assert!(entry.face_count >= 5);
        assert!(entry.aesthetic_score.is_some());
        assert!(entry
            .faces
            .iter()
            .all(|face| face.eye_x.is_some() && face.eye_y.is_some()));
        fs::remove_dir_all(&library).unwrap();
    }

    fs::remove_dir_all(&models_root).unwrap();
}

#[test]
fn face_umeyama_alignment_clustering_and_vip_priority_work() {
    use crate::core::{
        ai::FaceBox,
        db::{upsert_face_embeddings, CachedFaceEmbedding},
        faces::{
            align_face_112, cluster_people_in_connection, enrich_assistance_with_people,
            estimate_similarity_transform, merge_person_clusters, update_person_cluster,
            FACE_EMBEDDING_DIM, FACE_ID_MODEL_SIGNATURE,
        },
    };
    use crate::models::{AssistanceResult, FaceFocusMetric};

    // 1) Closed-form 2D similarity transform recovers exact scale + translation + rotation.
    let dst = [
        (38.2946, 51.6963),
        (73.5318, 51.5014),
        (56.0252, 71.7366),
        (41.5493, 92.3655),
        (70.7299, 92.2041),
    ];
    let src = dst.map(|(x, y)| (x * 2.0 + 40.0, y * 2.0 + 25.0));
    let (a, b, tx, ty) = estimate_similarity_transform(&src, &dst).expect("valid transform");
    assert!((a - 0.5).abs() < 1e-4, "a={a}");
    assert!(b.abs() < 1e-4, "b={b}");
    assert!((tx + 20.0).abs() < 1e-3, "tx={tx}");
    assert!((ty + 12.5).abs() < 1e-3, "ty={ty}");

    // 2) align_face_112 works for both 5-point landmarks and fallback bounding box.
    let img = image::RgbImage::from_fn(256, 256, |x, y| {
        image::Rgb([(x % 255) as u8, (y % 255) as u8, 128])
    });
    let face_with_kps = FaceBox {
        x1: 0.2,
        y1: 0.2,
        x2: 0.7,
        y2: 0.7,
        score: 0.95,
        left_eye: Some((0.35, 0.35)),
        right_eye: Some((0.55, 0.35)),
        landmarks: Some([
            (0.35, 0.35),
            (0.55, 0.35),
            (0.45, 0.45),
            (0.37, 0.55),
            (0.53, 0.55),
        ]),
    };
    let chip_aligned = align_face_112(&img, &face_with_kps);
    assert_eq!(chip_aligned.dimensions(), (112, 112));
    let chip_fallback = align_face_112(
        &img,
        &FaceBox {
            landmarks: None,
            ..face_with_kps
        },
    );
    assert_eq!(chip_fallback.dimensions(), (112, 112));

    // 3) Clustering, rename, VIP marking, merging, and VIP-aware blink/blur filtering.
    let root = test_directory("face-vip-clustering");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let db = DbState::default();

    let mut vec_a1 = vec![0.0_f32; FACE_EMBEDDING_DIM];
    vec_a1[0] = 1.0;
    let mut vec_a2 = vec![0.0_f32; FACE_EMBEDDING_DIM];
    vec_a2[0] = 0.98;
    vec_a2[1] = 0.199;
    let mut vec_b = vec![0.0_f32; FACE_EMBEDDING_DIM];
    vec_b[10] = 1.0;
    let mut vec_c = vec![0.0_f32; FACE_EMBEDDING_DIM];
    vec_c[20] = 1.0;

    let entries = vec![
        CachedFaceEmbedding {
            relative_path: "p1.jpg".into(),
            face_index: 0,
            size: 100,
            modified_at: 1,
            model_signature: FACE_ID_MODEL_SIGNATURE.into(),
            x1: 0.1,
            y1: 0.1,
            x2: 0.3,
            y2: 0.3,
            embedding: vec_b.clone(),
            person_id: None,
        },
        CachedFaceEmbedding {
            relative_path: "p1.jpg".into(),
            face_index: 1,
            size: 100,
            modified_at: 1,
            model_signature: FACE_ID_MODEL_SIGNATURE.into(),
            x1: 0.5,
            y1: 0.1,
            x2: 0.7,
            y2: 0.3,
            embedding: vec_a1.clone(),
            person_id: None,
        },
        CachedFaceEmbedding {
            relative_path: "p2.jpg".into(),
            face_index: 0,
            size: 100,
            modified_at: 1,
            model_signature: FACE_ID_MODEL_SIGNATURE.into(),
            x1: 0.2,
            y1: 0.2,
            x2: 0.4,
            y2: 0.4,
            embedding: vec_a2.clone(),
            person_id: None,
        },
        CachedFaceEmbedding {
            relative_path: "p3.jpg".into(),
            face_index: 0,
            size: 100,
            modified_at: 1,
            model_signature: FACE_ID_MODEL_SIGNATURE.into(),
            x1: 0.2,
            y1: 0.2,
            x2: 0.4,
            y2: 0.4,
            embedding: vec_c.clone(),
            person_id: None,
        },
    ];
    let clustered = db
        .with_manifest(&root, |conn, _| {
            upsert_face_embeddings(conn, &entries)?;
            cluster_people_in_connection(conn, 0.58)
        })
        .unwrap();
    assert_eq!(clustered.people.len(), 3);
    // Person A appeared in 2 photos (p1, p2) -> sorted first!
    let person_a = clustered.people[0].id;
    assert_eq!(clustered.people[0].photo_count, 2);

    // Rename person A to "新娘" and mark VIP.
    let updated =
        update_person_cluster(&root, &db, person_a, Some("新娘".into()), Some(true)).unwrap();
    assert_eq!(updated[0].name, "新娘");
    assert!(updated[0].is_vip);

    // Enrich p1.jpg where face 0 (background stranger) blinked & blurred, while face 1 (VIP 新娘) is sharp & open!
    let mut results = vec![AssistanceResult {
        failed_cache_writes: 0,
        relative_path: "p1.jpg".into(),
        blur_hint: true,
        blink_hint: true,
        exposure_hint: None,
        similar_group: None,
        eye_hint: Some("疑似閉眼".into()),
        sharpness_score: 50,
        aesthetic_score: Some(70),
        quality_score: 68,
        face_count: 2,
        faces: vec![
            FaceFocusMetric {
                x1: 0.1,
                y1: 0.1,
                x2: 0.3,
                y2: 0.3,
                sharpness_score: 18,
                eyes_closed: true,
                eye_open_prob: Some(0.1),
                eye_x: None,
                eye_y: None,
                person_id: None,
                person_name: None,
                is_vip: false,
            },
            FaceFocusMetric {
                x1: 0.5,
                y1: 0.1,
                x2: 0.7,
                y2: 0.3,
                sharpness_score: 82,
                eyes_closed: false,
                eye_open_prob: Some(0.95),
                eye_x: None,
                eye_y: None,
                person_id: None,
                person_name: None,
                is_vip: false,
            },
        ],
        recommended_best: false,
        summary: None,
        engine: "test".into(),
    }];
    db.with_manifest(&root, |conn, _| {
        enrich_assistance_with_people(conn, &mut results)
    })
    .unwrap();
    // VIP face sorted first (for `E` key), false blink/blur from background stranger cleared, quality boosted!
    assert!(results[0].faces[0].is_vip);
    assert_eq!(results[0].faces[0].person_name.as_deref(), Some("新娘"));
    assert!(!results[0].blink_hint);
    assert!(!results[0].blur_hint);
    assert_eq!(results[0].quality_score, 74);

    // Merge cluster C into person A.
    let person_c = updated[2].id;
    let merged = merge_person_clusters(&root, &db, person_a, vec![person_c]).unwrap();
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].photo_count, 3);
    assert!(merged[0].is_vip);

    drop(db);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn makernotes_parses_four_brands_subject_area_orientation_and_malformed_input() {
    use crate::core::makernotes::{orient_af_point, parse_makernotes};
    use crate::models::AfFocusPoint;

    // 1) Fujifilm MakerNote: FocusMode=AF (0x1022), FocusPixel=[3000, 1000] (0x1023), FilmMode=Classic Chrome (0x1401), ImageCount=1234 (0x1438)
    let mut fuji = Vec::new();
    fuji.extend_from_slice(b"FUJIFILM");
    fuji.extend_from_slice(&12_u32.to_le_bytes()); // IFD offset 12
    fuji.extend_from_slice(&4_u16.to_le_bytes()); // 4 entries
                                                  // Tag 0x1022 u16 count 1 value 0 (AF)
    fuji.extend_from_slice(&0x1022_u16.to_le_bytes());
    fuji.extend_from_slice(&3_u16.to_le_bytes());
    fuji.extend_from_slice(&1_u32.to_le_bytes());
    fuji.extend_from_slice(&0_u16.to_le_bytes());
    fuji.extend_from_slice(&0_u16.to_le_bytes());
    // Tag 0x1023 u16 count 2 inline [3000, 1000]
    fuji.extend_from_slice(&0x1023_u16.to_le_bytes());
    fuji.extend_from_slice(&3_u16.to_le_bytes());
    fuji.extend_from_slice(&2_u32.to_le_bytes());
    fuji.extend_from_slice(&3000_u16.to_le_bytes());
    fuji.extend_from_slice(&1000_u16.to_le_bytes());
    // Tag 0x1401 u16 count 1 value 0x600 (Classic Chrome)
    fuji.extend_from_slice(&0x1401_u16.to_le_bytes());
    fuji.extend_from_slice(&3_u16.to_le_bytes());
    fuji.extend_from_slice(&1_u32.to_le_bytes());
    fuji.extend_from_slice(&0x0600_u16.to_le_bytes());
    fuji.extend_from_slice(&0_u16.to_le_bytes());
    // Tag 0x1438 u32 count 1 value 1234
    fuji.extend_from_slice(&0x1438_u16.to_le_bytes());
    fuji.extend_from_slice(&4_u16.to_le_bytes());
    fuji.extend_from_slice(&1_u32.to_le_bytes());
    fuji.extend_from_slice(&1234_u32.to_le_bytes());

    let parsed = parse_makernotes(Some("FUJIFILM"), Some(&fuji), None, Some((6000, 4000)), 1);
    assert_eq!(parsed.focus_mode.as_deref(), Some("AF"));
    assert_eq!(parsed.film_simulation.as_deref(), Some("Classic Chrome"));
    assert_eq!(parsed.shutter_count, Some(1234));
    assert_eq!(parsed.af_points.len(), 1);
    assert!((parsed.af_points[0].x - 0.5).abs() < 1e-4);
    assert!((parsed.af_points[0].y - 0.25).abs() < 1e-4);

    // 2) Orientation 6 (90° CW): (0.5, 0.25) -> (1 - 0.25, 0.5) = (0.75, 0.5)
    let rotated = orient_af_point(
        AfFocusPoint {
            x: 0.5,
            y: 0.25,
            width: 0.06,
            height: 0.04,
            active: true,
        },
        6,
    );
    assert!((rotated.x - 0.75).abs() < 1e-4);
    assert!((rotated.y - 0.5).abs() < 1e-4);
    assert!((rotated.width - 0.04).abs() < 1e-4);
    assert!((rotated.height - 0.06).abs() < 1e-4);

    // 3) Sony FocusLocation (0x2027) + FocusMode (0x201B = AF-C)
    let mut sony = Vec::new();
    sony.extend_from_slice(b"SONY DSC \0\0\0");
    sony.extend_from_slice(&2_u16.to_le_bytes()); // 2 entries at offset 12
                                                  // Entry 1: 0x201B FocusMode = 3 (AF-C)
    sony.extend_from_slice(&0x201B_u16.to_le_bytes());
    sony.extend_from_slice(&3_u16.to_le_bytes());
    sony.extend_from_slice(&1_u32.to_le_bytes());
    sony.extend_from_slice(&3_u16.to_le_bytes());
    sony.extend_from_slice(&0_u16.to_le_bytes());
    // Entry 2: 0x2027 FocusLocation 4xu16 at offset 12 + 2 + 24 = 38
    let payload_off = 38_u32;
    sony.extend_from_slice(&0x2027_u16.to_le_bytes());
    sony.extend_from_slice(&3_u16.to_le_bytes());
    sony.extend_from_slice(&4_u32.to_le_bytes());
    sony.extend_from_slice(&payload_off.to_le_bytes());
    sony.extend_from_slice(&6000_u16.to_le_bytes());
    sony.extend_from_slice(&4000_u16.to_le_bytes());
    sony.extend_from_slice(&1500_u16.to_le_bytes());
    sony.extend_from_slice(&2000_u16.to_le_bytes());
    let sony_info = parse_makernotes(Some("SONY"), Some(&sony), None, None, 1);
    assert_eq!(sony_info.focus_mode.as_deref(), Some("AF-C"));
    assert_eq!(sony_info.af_points.len(), 1);
    assert!((sony_info.af_points[0].x - 0.25).abs() < 1e-4);
    assert!((sony_info.af_points[0].y - 0.5).abs() < 1e-4);

    // 4) Standard EXIF SubjectArea fallback + malformed/truncated MakerNotes never panic.
    let subject_info = parse_makernotes(
        Some("Apple"),
        Some(&[0xFF, 0xFE, 0x01]),
        Some(&[2000, 1000, 400, 300]),
        Some((4000, 3000)),
        1,
    );
    assert_eq!(subject_info.af_points.len(), 1);
    assert!((subject_info.af_points[0].x - 0.5).abs() < 1e-4);
    assert!((subject_info.af_points[0].width - 0.1).abs() < 1e-4);

    let garbage = parse_makernotes(Some("CANON"), Some(&[0xFF; 64]), None, Some((100, 100)), 1);
    assert!(garbage.af_points.is_empty());
}

#[test]
fn face_id_onnx_model_runs_end_to_end_when_present() {
    use crate::core::{
        ai::file_blake3_hex,
        faces::{embed_face_112, FaceIdState, FACE_EMBEDDING_DIM},
    };
    let Ok(models_dir) = std::env::var("CADRIS_TEST_FACE_ID_MODELS_DIR") else {
        return;
    };
    let path = PathBuf::from(&models_dir).join("w600k_mbf.onnx");
    if !path.exists() {
        return;
    }
    let digest = file_blake3_hex(&path).unwrap();
    eprintln!("w600k_mbf.onnx blake3={digest}");
    let state = FaceIdState::new(PathBuf::from(&models_dir));
    let session = state
        .loaded_session()
        .expect("load face id session")
        .expect("installed");
    let chip = image::RgbImage::from_fn(112, 112, |x, y| {
        image::Rgb([(x * 2) as u8, (y * 2) as u8, 120])
    });
    let emb = embed_face_112(&session, &chip).expect("valid 512-dim embedding");
    assert_eq!(emb.len(), FACE_EMBEDDING_DIM);
    let norm: f32 = emb.iter().map(|v| v * v).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-3, "norm={norm}");
}

#[test]
fn iptc_keywords_batch_xmp_merge_roundtrip_and_named_people_work() {
    use crate::commands::decisions::{save_iptc_batch_impl, save_keywords_batch_impl};
    use crate::core::export::{
        import_external_decisions_impl, merge_xmp_content_full, parse_xmp_metadata_full,
        read_export_rows_with_people, sync_inplace_xmp_sidecars, XmpPayload,
    };
    use crate::models::PhotoIptc;

    // 1) Merge full keywords + hierarchical subject + IPTC into existing ACR XMP without losing edits.
    let existing_acr = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="+0.65" xmp:Rating="1" /></rdf:RDF></x:xmpmeta>"#;
    let payload = XmpPayload {
        decision: "keep".into(),
        rating: 5,
        color_label: "blue".into(),
        note: "主視覺精選".into(),
        keywords: vec!["婚禮|新娘".into(), "逆光".into()],
        iptc: PhotoIptc {
            creator: Some("Alex Photographer".into()),
            copyright: Some("© 2026 Alex Studio".into()),
            city: Some("Taipei".into()),
            country: Some("Taiwan".into()),
        },
    };
    let merged = merge_xmp_content_full(Some(existing_acr), &payload);
    assert!(
        merged.contains("crs:Exposure2012=\"+0.65\""),
        "preserved ACR edits: {merged}"
    );
    assert!(merged.contains("photoshop:City=\"Taipei\""));
    assert!(merged.contains("photoshop:Country=\"Taiwan\""));
    assert!(merged.contains("lr:hierarchicalSubject"));

    let parsed = parse_xmp_metadata_full(&merged);
    assert_eq!(parsed.rating, Some(5));
    assert_eq!(parsed.color_label.as_deref(), Some("blue"));
    assert_eq!(parsed.note.as_deref(), Some("主視覺精選"));
    assert_eq!(parsed.keywords, vec!["婚禮|新娘", "逆光"]);
    assert_eq!(parsed.iptc.creator.as_deref(), Some("Alex Photographer"));
    assert_eq!(parsed.iptc.copyright.as_deref(), Some("© 2026 Alex Studio"));
    assert_eq!(parsed.iptc.city.as_deref(), Some("Taipei"));
    assert_eq!(parsed.iptc.country.as_deref(), Some("Taiwan"));

    // 2) End-to-end SQLite save_keywords_batch + save_iptc_batch + inplace XMP sync + re-import.
    let root = test_directory("iptc-keywords-roundtrip");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("frame.jpg"), b"photo").unwrap();
    let db = DbState::default();
    db.with_manifest(&root, |conn, _| {
        let photo = test_photo(&root, "frame.jpg");
        let mut fps = HashMap::new();
        fps.insert("frame.jpg".to_string(), "fp1".to_string());
        index_photos(conn, &[photo], &fps, &HashMap::new())
    })
    .unwrap();

    save_keywords_batch_impl(
        &db,
        &root,
        vec!["frame.jpg".into()],
        vec!["人像".into(), "夕陽".into()],
        "add",
    )
    .unwrap();
    save_keywords_batch_impl(
        &db,
        &root,
        vec!["frame.jpg".into()],
        vec!["夕陽".into()],
        "remove",
    )
    .unwrap();
    save_iptc_batch_impl(
        &db,
        &root,
        vec!["frame.jpg".into()],
        PhotoIptc {
            creator: Some("Cadris Tester".into()),
            copyright: None,
            city: Some("Kyoto".into()),
            country: Some("Japan".into()),
        },
        Some(vec!["旅遊|京都".into()]),
        "add",
        false,
    )
    .unwrap();

    let rows = db
        .with_manifest(&root, |conn, _| {
            read_export_rows_with_people(conn, None, false)
        })
        .unwrap();
    assert_eq!(rows[0].keywords, vec!["人像", "旅遊|京都"]);
    assert_eq!(rows[0].iptc.city.as_deref(), Some("Kyoto"));

    let sync_res = sync_inplace_xmp_sidecars(&root, rows, false).unwrap();
    assert_eq!(sync_res.written, 1);

    db.with_manifest(&root, |conn, _| {
        conn.execute("DELETE FROM decisions", []).unwrap();
        let imported = import_external_decisions_impl(conn, &root, "xmp", None, true)?;
        assert_eq!(imported.imported, 1);
        let extras = crate::core::db::read_decision_extras(conn)?;
        let meta = extras.get("frame.jpg").expect("reimported metadata");
        assert_eq!(meta.keywords, vec!["人像", "旅遊|京都"]);
        assert_eq!(meta.iptc.creator.as_deref(), Some("Cadris Tester"));
        assert_eq!(meta.iptc.city.as_deref(), Some("Kyoto"));
        Ok(())
    })
    .unwrap();

    drop(db);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn midi_message_parser_handles_notes_cc_encoders_and_program_change() {
    use crate::core::midi::parse_midi_message;

    // Note On ch 1 note 36 vel 100
    let note = parse_midi_message("X-Touch Mini", &[0x90, 36, 100]).expect("note on");
    assert_eq!(note.key, "midi:ch1:note:36");
    assert_eq!(note.kind, "note");
    // Note On with velocity 0 is Note Off -> ignored
    assert!(parse_midi_message("X-Touch Mini", &[0x90, 36, 0]).is_none());
    // CC relative encoder clockwise (value 1) vs counter-clockwise (value 65) vs button (127)
    let inc = parse_midi_message("X-Touch Mini", &[0xB2, 10, 1]).expect("cc inc");
    assert_eq!(inc.key, "midi:ch3:cc:10:inc");
    let dec = parse_midi_message("X-Touch Mini", &[0xB2, 10, 65]).expect("cc dec");
    assert_eq!(dec.key, "midi:ch3:cc:10:dec");
    let btn = parse_midi_message("X-Touch Mini", &[0xB0, 64, 127]).expect("cc btn");
    assert_eq!(btn.key, "midi:ch1:cc:64");
    assert!(parse_midi_message("X-Touch Mini", &[0xB0, 64, 0]).is_none());
    // Program change
    let pc = parse_midi_message("Pad", &[0xC1, 7]).expect("program change");
    assert_eq!(pc.key, "midi:ch2:pc:7");
    // Truncated packet ignored
    assert!(parse_midi_message("Pad", &[0x90]).is_none());
}

#[test]
fn manifest_upgrade_is_repeatable_and_rejects_future_versions() {
    let dir = tempfile::tempdir().unwrap();
    let db = open_manifest(dir.path()).unwrap();
    db.execute_batch("INSERT INTO decisions(relative_path,decision,rating,updated_at) VALUES ('x.jpg','keep',4,1);
    ALTER TABLE library_photos DROP COLUMN gps_lat;
    ALTER TABLE library_photos DROP COLUMN gps_lon;
    ALTER TABLE library_photos DROP COLUMN gps_place;
    PRAGMA user_version=14;").unwrap();
    drop(db);
    for _ in 0..2 {
        let db = open_manifest(dir.path()).unwrap();
        db.prepare("SELECT gps_lat,gps_lon,gps_place FROM library_photos")
            .unwrap();
        assert_eq!(read_decisions(&db).unwrap()["x.jpg"], ("keep".into(), 4));
    }
    let db = open_manifest(dir.path()).unwrap();
    db.execute_batch("PRAGMA user_version=9999;").unwrap();
    drop(db);
    assert!(open_manifest(dir.path()).is_err());
}

#[test]
fn thumbnail_slot_does_not_deadlock_when_worker_uses_rayon_while_holding_image_budget() {
    use rayon::prelude::*;
    use std::sync::{mpsc, Arc, Barrier};

    let (done_tx, done_rx) = mpsc::channel();
    let worker_count = 8_usize;
    let barrier = Arc::new(Barrier::new(worker_count));

    for idx in 0..worker_count {
        let tx = done_tx.clone();
        let barrier = Arc::clone(&barrier);
        std::thread::spawn(move || {
            barrier.wait();
            let _slot = crate::core::thumbnails::acquire_thumbnail_slot();
            // Request > half the 512 MiB budget so concurrent workers contend on `BUDGET.admission`
            // and wait on `BUDGET.changed` while one holder executes Rayon parallel work
            // (matching `rawler` / `jxl-oxide` inside `thumbnail_for`).
            let _permit = crate::core::image_budget::reserve(384 << 20);
            let sum: u64 = (0_u64..1024).into_par_iter().map(|v| v + idx as u64).sum();
            assert!(sum > 0);
            let _ = tx.send(idx);
        });
    }
    drop(done_tx);

    let mut finished = 0_usize;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while finished < worker_count {
        let remaining = deadline
            .checked_duration_since(std::time::Instant::now())
            .expect("thumbnail workers deadlocked while combining image_budget and rayon");
        done_rx
            .recv_timeout(remaining)
            .expect("thumbnail workers deadlocked while combining image_budget and rayon");
        finished += 1;
    }
    assert_eq!(finished, worker_count);
}

#[test]
fn tiff_raw_original_skips_rust_tiff_ifd0_decoder_and_reads_bounded_exif_orientation() {
    use crate::core::thumbnails::{
        create_rust_thumbnail, read_bounded_exif, read_raw_exif_orientation,
    };

    let root = test_directory("raw-tiff-ifd0-guard");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    // Save a valid 16x12 TIFF masquerading as a .dng (simulating TIFF-based RAW IFD0 tiny preview).
    let tiny_dng = root.join("tiny_ifd0.dng");
    let img = image::RgbImage::from_pixel(16, 12, image::Rgb([10, 20, 30]));
    img.save_with_format(&tiny_dng, image::ImageFormat::Tiff)
        .unwrap();
    let out = root.join("out.jpg");
    assert_eq!(
        create_rust_thumbnail(&tiny_dng, &out, ThumbnailVariant::Original, "balanced").unwrap(),
        None,
        "create_rust_thumbnail must skip TIFF-based RAW files instead of decoding tiny IFD0"
    );

    // Synthetic TIFF LE header with Orientation = 6 (Rotate90) at IFD0.
    let tiff_rot6: [u8; 26] = [
        b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, // LE TIFF, IFD0 @ 8
        0x01, 0x00, // 1 entry
        0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00,
        0x00, // Orientation = 6
        0x00, 0x00, 0x00, 0x00, // next IFD = 0
    ];
    let nef_path = root.join("orient.nef");
    fs::write(&nef_path, tiff_rot6).unwrap();
    assert_eq!(
        read_raw_exif_orientation(&nef_path),
        Some(image::metadata::Orientation::Rotate90)
    );
    let mut nef_file = fs::File::open(&nef_path).unwrap();
    assert!(read_bounded_exif(&mut nef_file, &tiff_rot6, tiff_rot6.len() as u64).is_some());

    // Synthetic CR3 ISO-BMFF with `moov -> uuid(CANON_CR3_META_UUID) -> CMT1(tiff_rot6)`.
    let box_bytes = |kind: &[u8; 4], payload: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    };
    let cmt1 = box_bytes(b"CMT1", &tiff_rot6);
    let canon_meta_uuid: [u8; 16] = [
        0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x66,
        0x36,
    ];
    let mut uuid_payload = Vec::new();
    uuid_payload.extend_from_slice(&canon_meta_uuid);
    uuid_payload.extend_from_slice(&cmt1);
    let moov = box_bytes(b"moov", &box_bytes(b"uuid", &uuid_payload));
    let mut ftyp_payload = Vec::new();
    ftyp_payload.extend_from_slice(b"crx ");
    ftyp_payload.extend_from_slice(&1_u32.to_be_bytes());
    ftyp_payload.extend_from_slice(b"crx isom");
    let mut cr3 = box_bytes(b"ftyp", &ftyp_payload);
    cr3.extend_from_slice(&moov);
    let cr3_path = root.join("orient.cr3");
    fs::write(&cr3_path, &cr3).unwrap();
    assert_eq!(
        read_raw_exif_orientation(&cr3_path),
        Some(image::metadata::Orientation::Rotate90)
    );
    let mut cr3_file = fs::File::open(&cr3_path).unwrap();
    assert!(read_bounded_exif(&mut cr3_file, &cr3, cr3.len() as u64).is_some());

    fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
#[test]
fn open_manifest_rejects_sqlite_wal_symlink() {
    use std::os::unix::fs::symlink;

    let root = test_directory("manifest-wal-symlink");
    let _ = fs::remove_dir_all(&root);
    let cadris_dir = root.join(".cadris");
    fs::create_dir_all(&cadris_dir).unwrap();
    let outside = root.join("outside-target.bin");
    fs::write(&outside, b"do-not-touch").unwrap();
    symlink(&outside, cadris_dir.join("manifest.sqlite-wal")).unwrap();

    let err = open_manifest(&root).unwrap_err();
    assert!(
        err.contains("符號連結") || err.contains("不是一般檔案"),
        "unexpected error: {err}"
    );

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn json_import_sanitizes_iptc_and_note_control_chars_and_models_omit_none() {
    use crate::core::export::import_external_decisions_impl;
    use crate::models::{AssistanceResult, CacheStatus};

    let root = test_directory("json-import-sanitize");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("shot.jpg"), b"jpg").unwrap();

    let mut conn = open_manifest(&root).unwrap();
    let photos = vec![test_photo(&root, "shot.jpg")];
    let fingerprints = HashMap::from([("shot.jpg".to_string(), "fp-s".to_string())]);
    index_photos(&mut conn, &photos, &fingerprints, &HashMap::new()).unwrap();

    let long_creator = format!("  Alice\x00\x07{}  ", "X".repeat(300));
    let payload = serde_json::json!({
        "decisions": [{
            "relativePath": "shot.jpg",
            "decision": "keep",
            "rating": 4,
            "note": "line1\x00\x08\nline2",
            "iptc": {
                "creator": long_creator,
                "city": "Tai\x1bpei"
            }
        }]
    });
    let json_path = root.join("import.json");
    fs::write(&json_path, serde_json::to_string(&payload).unwrap()).unwrap();

    let imported =
        import_external_decisions_impl(&mut conn, &root, "json", Some(&json_path), true).unwrap();
    assert_eq!(imported.imported, 1);

    let extras = crate::core::db::read_decision_extras(&conn).unwrap();
    let meta = extras.get("shot.jpg").expect("imported shot metadata");
    assert_eq!(meta.note, "line1\nline2");
    let creator = meta.iptc.creator.as_deref().expect("sanitized creator");
    assert!(!creator.chars().any(|c| c.is_control()));
    assert_eq!(creator.chars().count(), 256);
    assert_eq!(meta.iptc.city.as_deref(), Some("Taipei"));

    // Verify Option<T> None fields omit null keys in JSON to match TypeScript optional properties.
    let cache_json = serde_json::to_value(CacheStatus {
        bytes: 0,
        files: 0,
        limit_mb: 1024,
        available_bytes: None,
        failures: vec![],
    })
    .unwrap();
    assert!(cache_json.get("availableBytes").is_none());

    let assist_json = serde_json::to_value(AssistanceResult {
        failed_cache_writes: 0,
        relative_path: "shot.jpg".into(),
        blur_hint: false,
        blink_hint: false,
        exposure_hint: None,
        similar_group: None,
        eye_hint: None,
        sharpness_score: 85,
        aesthetic_score: None,
        quality_score: 80,
        face_count: 0,
        faces: vec![],
        recommended_best: false,
        summary: None,
        engine: "heuristic".into(),
    })
    .unwrap();
    assert!(assist_json.get("aestheticScore").is_none());
    assert!(assist_json.get("exposureHint").is_none());

    drop(conn);
    fs::remove_dir_all(&root).unwrap();
}
