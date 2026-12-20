use crate::core::ingest::{
    datetime::CivilDateTime,
    engine::{execute_ingest_plan, export_ingest_report, retry_failed_entries},
    planner::{build_ingest_plan, sanitize_segment, scan_sources},
    types::{
        IngestExtCase, IngestFolderMode, IngestPlanRequest, IngestRenameMode, IngestSourceInput,
        IngestVerifyMode,
    },
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn unique_temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("cadris-ingest-test-{name}-{nanos}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_test_file(path: &Path, data: &[u8], mtime_secs: u64) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, data).expect("write test file");
    let mtime = UNIX_EPOCH + Duration::from_secs(mtime_secs);
    let _ = fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(mtime));
}

/// Builds a minimal valid JPEG containing an EXIF APP1 block with DateTimeOriginal & SubSecTimeOriginal.
fn minimal_jpeg_with_exif(date_str: &str, subsec: &str) -> Vec<u8> {
    // TIFF little-endian header + IFD0 (1 entry: ExifIFD pointer) + ExifIFD (2 entries: DateTimeOriginal, SubSecTimeOriginal).
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II"); // Little endian
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8

    // IFD0 at offset 8: 1 entry (12 bytes) + next IFD (4 bytes) = 18 bytes -> ends at offset 26
    let exif_ifd_offset: u32 = 26;
    tiff.extend_from_slice(&1u16.to_le_bytes());
    // Tag 0x8769 (ExifIFDPointer), LONG (4), count 1, value = exif_ifd_offset
    tiff.extend_from_slice(&0x8769u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&exif_ifd_offset.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0

    // ExifIFD at offset 26: 2 entries (2*12=24) + count(2) + next(4) = 30 -> ends at offset 56
    let date_bytes = format!("{date_str}\0").into_bytes();
    let subsec_bytes = format!("{subsec}\0").into_bytes();
    let date_offset: u32 = 56;
    let subsec_offset: u32 = date_offset + date_bytes.len() as u32;

    tiff.extend_from_slice(&2u16.to_le_bytes());
    // Tag 0x9003 (DateTimeOriginal), ASCII (2)
    tiff.extend_from_slice(&0x9003u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&(date_bytes.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&date_offset.to_le_bytes());
    // Tag 0x9291 (SubSecTimeOriginal), ASCII (2)
    tiff.extend_from_slice(&0x9291u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&(subsec_bytes.len() as u32).to_le_bytes());
    if subsec_bytes.len() <= 4 {
        let mut inline = [0u8; 4];
        inline[..subsec_bytes.len()].copy_from_slice(&subsec_bytes);
        tiff.extend_from_slice(&inline);
    } else {
        tiff.extend_from_slice(&subsec_offset.to_le_bytes());
    }
    tiff.extend_from_slice(&0u32.to_le_bytes());

    tiff.extend_from_slice(&date_bytes);
    if subsec_bytes.len() > 4 {
        tiff.extend_from_slice(&subsec_bytes);
    }

    let mut app1_payload = b"Exif\0\0".to_vec();
    app1_payload.extend_from_slice(&tiff);
    let app1_len = (app1_payload.len() + 2) as u16;

    let mut jpeg = Vec::new();
    jpeg.extend_from_slice(&[0xFF, 0xD8]); // SOI
    jpeg.extend_from_slice(&[0xFF, 0xE1]); // APP1
    jpeg.extend_from_slice(&app1_len.to_be_bytes());
    jpeg.extend_from_slice(&app1_payload);
    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
    jpeg
}

#[test]
fn civil_datetime_leap_year_and_offsets() {
    let dt = CivilDateTime::parse("2024:02:28 23:59:30").expect("parse leap date");
    let next = dt.add_seconds(60);
    assert_eq!(next.format_display(), "2024-02-29 00:00:30");

    let prev_year = CivilDateTime::parse("2026-01-01 00:00:10")
        .expect("parse new year")
        .add_seconds(-20);
    assert_eq!(prev_year.format_display(), "2025-12-31 23:59:50");

    let ancient = CivilDateTime::parse("2000:01:01 00:00:00").expect("parse 2000");
    assert!(ancient.is_anomalous().is_some());
}

#[test]
fn sanitize_segment_blocks_traversal_and_reserved_names() {
    assert_eq!(sanitize_segment("../evil/path", "IMG"), "evil_path");
    assert_eq!(sanitize_segment("CON", "IMG"), "_CON");
    assert_eq!(sanitize_segment("nul", "IMG"), "_nul");
    assert_eq!(sanitize_segment("...", "IMG"), "IMG");
    assert_eq!(
        sanitize_segment("Wedding:Taipei*2026?", "IMG"),
        "Wedding_Taipei_2026"
    );
}

#[test]
fn multi_card_pair_protection_prefix_seq_dedup_and_dual_write() {
    let base = unique_temp_dir("full-flow");
    let card_a = base.join("card-a");
    let card_b = base.join("card-b");
    let primary = base.join("primary");
    let secondary = base.join("secondary");

    // Card A: RAW + JPG pair + video
    let jpg_1 = minimal_jpeg_with_exif("2026:12:16 10:00:05", "42");
    write_test_file(
        &card_a.join("DCIM/100MSDCF/DSC00100.JPG"),
        &jpg_1,
        1_797_415_205,
    );
    write_test_file(
        &card_a.join("DCIM/100MSDCF/DSC00100.ARW"),
        b"RAW-PAYLOAD-FOR-DSC00100-UNIQUE",
        1_797_415_205,
    );
    write_test_file(
        &card_a.join("PRIVATE/CLIP01.MP4"),
        b"VIDEO-PAYLOAD-001",
        1_797_415_210,
    );

    // Card B: contains 1 duplicate of DSC00100.JPG (simulating dual-slot backup!) + 1 new photo taken 60s earlier on a drifted clock (+65s -> becomes 10:00:07, AFTER DSC00100!)
    write_test_file(
        &card_b.join("DCIM/100MSDCF/DSC00100.JPG"),
        &jpg_1,
        1_797_415_205,
    );
    let jpg_2 = minimal_jpeg_with_exif("2026:12:16 09:59:02", "15");
    write_test_file(
        &card_b.join("DCIM/100MSDCF/DSC00200.JPG"),
        &jpg_2,
        1_797_415_142,
    );

    let sources = vec![
        IngestSourceInput {
            id: "card-a".into(),
            label: "CardA".into(),
            path: card_a.to_string_lossy().into_owned(),
            removable: false,
            offset_seconds: 0,
        },
        IngestSourceInput {
            id: "card-b".into(),
            label: "CardB".into(),
            path: card_b.to_string_lossy().into_owned(),
            removable: false,
            offset_seconds: 65, // Shifts 09:59:02 -> 10:00:07
        },
    ];

    let (cached_scan, scan_summary) =
        scan_sources("scan-1".into(), &sources).expect("scan sources");
    assert_eq!(scan_summary.total_files, 5);

    // Test PrefixSeq mode ("Wedding_0010", "Wedding_0011", ...) + MediaTypeSplit + Dual destinations + ReadBack
    let req = IngestPlanRequest {
        date_filter: None,
        excluded_keys: vec![],
        scan_id: "scan-1".into(),
        sources: sources.clone(),
        camera_offsets: HashMap::new(),
        primary_destination: primary.to_string_lossy().into_owned(),
        secondary_destination: Some(secondary.to_string_lossy().into_owned()),
        include_videos: true,
        include_sidecars: true,
        rename_mode: IngestRenameMode::PrefixSeq,
        custom_template: String::new(),
        prefix: "Wedding".into(),
        job_name: "Taipei".into(),
        seq_digits: 4,
        start_seq: 10,
        continue_seq_from_ledger: true,
        ext_case: IngestExtCase::Upper,
        folder_mode: IngestFolderMode::MediaTypeSplit,
        custom_folder_template: String::new(),
        skip_duplicates: true,
        verify_mode: IngestVerifyMode::ReadBack,
        hdd_serial_write: false,
        auto_eject: false,
    };

    let plan = build_ingest_plan("plan-1".into(), &cached_scan, req.clone()).expect("build plan");
    // 5 scanned files: 1 dual-slot duplicate skipped -> 4 files to copy.
    assert_eq!(plan.summary.skipped_dual_slot_count, 1);
    assert_eq!(plan.summary.to_copy_count, 4);

    // Verify RAW + JPG pair share exact same sequence number Wedding_0010 in RAW/ and JPG/!
    let targets: Vec<String> = plan
        .items
        .iter()
        .map(|i| i.target_relative.clone())
        .collect();
    assert!(targets.contains(&"2026-12-16/RAW/Wedding_0010.ARW".to_string()));
    assert!(targets.contains(&"2026-12-16/JPG/Wedding_0010.JPG".to_string()));
    // Card B's photo shifted by +65s (10:00:07) comes AFTER Card A's 10:00:05 pair -> Wedding_0011!
    assert!(targets.contains(&"2026-12-16/JPG/Wedding_0011.JPG".to_string()));
    // Video at 10:00:10 -> Wedding_0012 in VIDEO/!
    assert!(targets.contains(&"2026-12-16/VIDEO/Wedding_0012.MP4".to_string()));

    // Execute ingest to both primary & secondary with ReadBack verification.
    let cancel = Arc::new(AtomicBool::new(false));
    let completed =
        execute_ingest_plan("job-1".into(), &plan, cancel, None).expect("execute ingest");
    assert!(!completed.result.cancelled);
    assert_eq!(completed.result.failed_entries.len(), 0);
    assert_eq!(completed.result.copied_files, 4);
    assert_eq!(completed.result.verified_files, 4);
    assert!(primary.join("2026-12-16/RAW/Wedding_0010.ARW").is_file());
    assert!(secondary.join("2026-12-16/RAW/Wedding_0010.ARW").is_file());

    for mode in [IngestVerifyMode::StreamHash, IngestVerifyMode::SizeOnly] {
        let mut quick = req.clone();
        quick.verify_mode = mode;
        quick.primary_destination = base
            .join(format!("{mode:?}"))
            .to_string_lossy()
            .into_owned();
        quick.secondary_destination = None;
        let quick_plan = build_ingest_plan("quick".into(), &cached_scan, quick).unwrap();
        let quick_job = execute_ingest_plan(
            "quick".into(),
            &quick_plan,
            Arc::new(AtomicBool::new(false)),
            None,
        )
        .unwrap();
        assert_eq!(quick_job.result.copied_files, 4);
        assert_eq!(quick_job.result.verified_files, 0);
        assert!(quick_job.result.safe_to_eject_sources.is_empty());
    }

    // Re-plan identical cards -> all remaining 4 files should be skipped via ledger!
    let plan2 = build_ingest_plan("plan-2".into(), &cached_scan, req).expect("build plan 2");
    assert_eq!(plan2.summary.to_copy_count, 0);
    assert_eq!(plan2.summary.skipped_ledger_count, 4);
    assert_eq!(plan2.summary.skipped_dual_slot_count, 1);
    assert_eq!(plan2.summary.effective_start_seq, 13);

    let damaged = primary.join("2026-12-16/RAW/Wedding_0010.ARW");
    fs::write(
        &damaged,
        vec![0; fs::metadata(&damaged).unwrap().len() as usize],
    )
    .unwrap();
    let repair = build_ingest_plan("repair".into(), &cached_scan, plan2.request.clone()).unwrap();
    assert_eq!(repair.summary.to_copy_count, 1);
    let fixed = execute_ingest_plan(
        "repair".into(),
        &repair,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert_eq!(fixed.result.verified_files, 1);

    // Export ASC MHL and Markdown reports
    let mhl_path = base.join("report.mhl");
    let md_path = base.join("report.md");
    let mhl_res =
        export_ingest_report(&completed, "mhl", &mhl_path.to_string_lossy()).expect("export mhl");
    assert_eq!(mhl_res.entry_count, 4);
    let mhl_xml = fs::read_to_string(&mhl_path).expect("read mhl");
    assert!(mhl_xml.contains("<hashlist version=\"1.1\">"));
    assert!(mhl_xml.contains("<blake3>"));
    assert!(export_ingest_report(&completed, "mhl", &mhl_path.to_string_lossy()).is_err());
    assert!(export_ingest_report(
        &completed,
        "markdown",
        &base.join("image.jpg").to_string_lossy()
    )
    .is_err());

    let md_res = export_ingest_report(&completed, "markdown", &md_path.to_string_lossy())
        .expect("export md");
    assert_eq!(md_res.entry_count, 4);
    let md_text = fs::read_to_string(&md_path).expect("read md");
    assert!(md_text.contains("Wedding_0010.ARW"));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn secondary_failure_is_isolated_and_retryable() {
    let base = unique_temp_dir("retry-sec");
    let card_a = base.join("card-a");
    let primary = base.join("primary");
    let secondary_file_blocker = base.join("secondary-is-a-file");

    let jpg_1 = minimal_jpeg_with_exif("2026:12:16 12:30:00", "05");
    write_test_file(&card_a.join("DCIM/DSC00001.JPG"), &jpg_1, 1_797_424_200);
    // Put a regular file where secondary directory is expected to force secondary failure while primary succeeds!
    fs::write(&secondary_file_blocker, b"blocker").expect("write blocker");

    let sources = vec![IngestSourceInput {
        id: "card-a".into(),
        label: "CardA".into(),
        path: card_a.to_string_lossy().into_owned(),
        removable: true,
        offset_seconds: 0,
    }];
    let (cached_scan, _) = scan_sources("scan-retry".into(), &sources).expect("scan");
    let req = IngestPlanRequest {
        date_filter: None,
        excluded_keys: vec![],
        scan_id: "scan-retry".into(),
        sources,
        camera_offsets: HashMap::new(),
        primary_destination: primary.to_string_lossy().into_owned(),
        secondary_destination: Some(secondary_file_blocker.to_string_lossy().into_owned()),
        include_videos: false,
        include_sidecars: false,
        rename_mode: IngestRenameMode::TimestampSubsec,
        custom_template: String::new(),
        prefix: String::new(),
        job_name: String::new(),
        seq_digits: 4,
        start_seq: 1,
        continue_seq_from_ledger: false,
        ext_case: IngestExtCase::Keep,
        folder_mode: IngestFolderMode::Date,
        custom_folder_template: String::new(),
        skip_duplicates: true,
        verify_mode: IngestVerifyMode::ReadBack,
        hdd_serial_write: false,
        auto_eject: false,
    };

    let plan = build_ingest_plan("plan-r".into(), &cached_scan, req).expect("plan");
    // Override space check only in test by executing after plan exists:
    let mut plan_exec = plan.clone();
    for s in &mut plan_exec.summary.spaces {
        s.sufficient = true;
    }

    let completed = execute_ingest_plan(
        "job-r".into(),
        &plan_exec,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .expect("execute");

    // Primary succeeded, Secondary failed, Safe Eject MUST be locked!
    assert!(primary.join("2026-12-16/20261216_123000_05.JPG").is_file());
    assert_eq!(completed.result.failed_entries.len(), 1);
    assert_eq!(
        completed.result.failed_entries[0].destination_role,
        "secondary"
    );
    assert!(completed.result.safe_to_eject_sources.is_empty());

    fs::remove_file(&secondary_file_blocker).unwrap();
    let mut cancelled = completed.clone();
    cancelled.result.cancelled = true;
    cancelled.result.total_files += 1;
    let retried_cancel = retry_failed_entries(&cancelled, Arc::new(AtomicBool::new(false)), None);
    assert!(
        retried_cancel.is_err()
            || retried_cancel
                .unwrap()
                .result
                .safe_to_eject_sources
                .is_empty()
    );

    // Remove the file blocker so secondary can now succeed, then retry failed destination only!
    assert!(!secondary_file_blocker.exists());
    let src = card_a.join("DCIM/DSC00001.JPG");
    let mut changed = jpg_1.clone();
    changed[0] ^= 1;
    write_test_file(&src, &changed, 1_797_424_200);
    let stale = retry_failed_entries(&completed, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert_eq!(stale.result.failed_entries.len(), 1);
    assert!(stale.result.safe_to_eject_sources.is_empty());
    write_test_file(&src, &jpg_1, 1_797_424_200);
    let retried = retry_failed_entries(&completed, Arc::new(AtomicBool::new(false)), None)
        .expect("retry failed");
    assert!(retried.result.failed_entries.is_empty());
    assert!(secondary_file_blocker
        .join("2026-12-16/20261216_123000_05.JPG")
        .is_file());
    assert_eq!(
        retried.result.safe_to_eject_sources,
        vec!["card-a".to_string()]
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn sampled_matches_are_not_proof_and_late_targets_are_preserved() {
    let base = unique_temp_dir("integrity");
    let primary = base.join("primary");
    let secondary = base.join("secondary");
    let mut bytes = vec![1; 192 * 1024];
    let mut sources = vec![];
    for id in ["a", "b"] {
        let card = base.join(id);
        bytes[90_000] += 1;
        write_test_file(&card.join("DCIM/a.mp4"), &bytes, 1_700_000_000);
        sources.push(IngestSourceInput {
            id: id.into(),
            label: id.into(),
            path: card.to_string_lossy().into_owned(),
            removable: false,
            offset_seconds: 0,
        });
    }
    let (scan, _) = scan_sources("scan-1".into(), &sources).unwrap();
    let req = IngestPlanRequest {
        date_filter: None,
        excluded_keys: vec![],
        scan_id: "scan-1".into(),
        sources: sources.clone(),
        camera_offsets: HashMap::new(),
        primary_destination: primary.to_string_lossy().into_owned(),
        secondary_destination: Some(secondary.to_string_lossy().into_owned()),
        include_videos: true,
        include_sidecars: true,
        rename_mode: IngestRenameMode::PrefixSeq,
        custom_template: String::new(),
        prefix: "Wedding".into(),
        job_name: "Taipei".into(),
        seq_digits: 4,
        start_seq: 10,
        continue_seq_from_ledger: true,
        ext_case: IngestExtCase::Upper,
        folder_mode: IngestFolderMode::MediaTypeSplit,
        custom_folder_template: String::new(),
        skip_duplicates: true,
        verify_mode: IngestVerifyMode::ReadBack,
        hdd_serial_write: false,
        auto_eject: false,
    };
    let plan = build_ingest_plan("plan".into(), &scan, req.clone()).unwrap();
    assert_eq!(plan.items.len(), 2);
    let target = primary.join(&plan.items[0].target_relative);
    write_test_file(&target, b"existing", 1_700_000_000);
    let changed = &plan.items[1].source_path;
    write_test_file(changed, b"short", 1_700_000_000);
    let result = execute_ingest_plan("job".into(), &plan, Arc::new(AtomicBool::new(false)), None);
    assert_eq!(fs::read(target).unwrap(), b"existing");
    let result = result.expect("unaffected destinations continue");
    assert_eq!(result.result.failed_entries.len(), 3);
    assert_eq!(result.result.verified_files, 0);
    assert!(!primary.join(&plan.items[1].target_relative).exists());
    assert!(!secondary.join(&plan.items[1].target_relative).exists());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn late_scan_cannot_replace_the_current_plan() {
    let state = super::IngestState::default();
    let old = state.reserve_scan();
    let current = state.reserve_scan();
    for id in [&current, &old] {
        state.store_scan(super::planner::CachedScan {
            scan_id: id.clone(),
            files: vec![],
            source_meta: HashMap::new(),
        });
    }
    assert!(state.reserve_plan(&current).is_some());
    assert!(state.reserve_plan(&old).is_none());
}

#[test]
fn retry_clears_stale_warnings_and_cancel_during_retry_preserves_retryability() {
    let base = unique_temp_dir("retry-cancel-warnings");
    let card_a = base.join("card-a");
    let primary = base.join("primary");
    let secondary_blocker = base.join("secondary");

    let jpg_1 = minimal_jpeg_with_exif("2026:12:16 14:00:00", "11");
    write_test_file(&card_a.join("DCIM/DSC00001.JPG"), &jpg_1, 1_797_429_600);
    fs::write(&secondary_blocker, b"blocker").unwrap();

    let sources = vec![IngestSourceInput {
        id: "card-a".into(),
        label: "CardA".into(),
        path: card_a.to_string_lossy().into_owned(),
        removable: true,
        offset_seconds: 0,
    }];
    let (cached_scan, _) = scan_sources("scan-rcw".into(), &sources).unwrap();
    let req = IngestPlanRequest {
        date_filter: None,
        excluded_keys: vec![],
        scan_id: "scan-rcw".into(),
        sources,
        camera_offsets: HashMap::new(),
        primary_destination: primary.to_string_lossy().into_owned(),
        secondary_destination: Some(secondary_blocker.to_string_lossy().into_owned()),
        include_videos: false,
        include_sidecars: false,
        rename_mode: IngestRenameMode::TimestampSubsec,
        custom_template: String::new(),
        prefix: String::new(),
        job_name: String::new(),
        seq_digits: 4,
        start_seq: 1,
        continue_seq_from_ledger: false,
        ext_case: IngestExtCase::Keep,
        folder_mode: IngestFolderMode::Date,
        custom_folder_template: String::new(),
        skip_duplicates: true,
        verify_mode: IngestVerifyMode::ReadBack,
        hdd_serial_write: false,
        auto_eject: false,
    };

    let mut plan = build_ingest_plan("plan-rcw".into(), &cached_scan, req).unwrap();
    for s in &mut plan.summary.spaces {
        s.sufficient = true;
    }

    let mut completed = execute_ingest_plan(
        "job-rcw".into(),
        &plan,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert_eq!(completed.result.failed_entries.len(), 1);
    completed
        .result
        .warnings
        .push("無法保存備份帳本：模擬前次暫時錯誤".into());
    let original_error = completed.result.failed_entries[0].error.clone();

    // Cancelling a retry must preserve the original failure reason and MUST NOT poison `cancelled = true`
    // so the user can still retry again once the blocker is cleared.
    let cancelled_retry =
        retry_failed_entries(&completed, Arc::new(AtomicBool::new(true)), None).unwrap();
    assert!(!cancelled_retry.result.cancelled);
    assert_eq!(cancelled_retry.result.failed_entries.len(), 1);
    assert_eq!(
        cancelled_retry.result.failed_entries[0].error,
        original_error
    );
    assert!(cancelled_retry.result.safe_to_eject_sources.is_empty());

    // Now clear the blocker and retry from `cancelled_retry` -> succeeds cleanly with cleared warnings!
    fs::remove_file(&secondary_blocker).unwrap();
    let recovered =
        retry_failed_entries(&cancelled_retry, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert!(recovered.result.failed_entries.is_empty());
    assert!(recovered.result.warnings.is_empty());
    assert_eq!(
        recovered.result.safe_to_eject_sources,
        vec!["card-a".to_string()]
    );

    let _ = fs::remove_dir_all(&base);
}

fn browse_fixture(root: &Path) -> (super::planner::CachedScan, IngestPlanRequest) {
    let card = root.join("source");
    for (name, time) in [
        ("DCIM/1.JPG", "2026:12:16 23:59:59"),
        ("DCIM/2.JPG", "2026:12:15 16:00:00"),
    ] {
        write_test_file(
            &card.join(name),
            &minimal_jpeg_with_exif(time, "01"),
            1_797_429_600,
        );
    }
    write_test_file(&card.join("DCIM/1.ARW"), b"raw", 1_797_429_600);
    write_test_file(&card.join("DCIM/1.XMP"), b"sidecar", 1_797_429_600);
    let sources = vec![IngestSourceInput {
        id: "a".into(),
        label: "card".into(),
        path: card.to_string_lossy().into(),
        removable: true,
        offset_seconds: 0,
    }];
    let (scan, summary) = scan_sources("scan".into(), &sources).unwrap();
    assert_eq!(summary.available_dates[0].file_count, 3);
    assert_eq!(summary.files.len(), 4);
    assert!(!serde_json::to_string(&summary.files)
        .unwrap()
        .contains("absolutePath"));
    let req=serde_json::from_value(serde_json::json!({
        "scanId":"scan","sources":sources,"primaryDestination":root.join("dest"),
        "renameMode":"original","folderMode":"date","extCase":"keep","verifyMode":"readBack","autoEject":true
    })).unwrap();
    (scan, req)
}

#[test]
fn date_filter_restricts_plan_and_locks_auto_eject_as_partial_backup() {
    let base = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(base.path());
    req.sources[0].offset_seconds = 2;
    req.date_filter = Some(super::types::IngestDateFilter::SpecificDate {
        date: "2026-12-17".into(),
    });
    let plan = build_ingest_plan("p".into(), &scan, req).unwrap();
    assert_eq!(plan.summary.excluded_date_count, 1);
    assert_eq!(plan.summary.to_copy_count, 3);
    assert_eq!(plan.files_in("primary", "2026-12-17").len(), 3);
    let job =
        execute_ingest_plan("test".into(), &plan, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert_eq!(job.result.partial_verified_sources["a"], 1);
    assert!(job.result.safe_to_eject_sources.is_empty());
    assert!(job.result.auto_ejected_sources.is_empty());
    assert!(!base.path().join("dest/2026-12-15").exists());
}

#[test]
fn manual_exclusion_respects_selected_subset_and_reports_remaining_count() {
    let base = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(base.path());
    req.excluded_keys = vec!["a::DCIM/1.ARW".into()];
    let plan = build_ingest_plan("p".into(), &scan, req).unwrap();
    assert_eq!(plan.summary.excluded_manual_count, 3);
    assert_eq!(plan.items.len(), 1);
    let job =
        execute_ingest_plan("job".into(), &plan, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert_eq!(job.result.partial_verified_sources["a"], 3);
    assert!(job.result.safe_to_eject_sources.is_empty());
    let mut quick = plan.clone();
    quick.request.verify_mode = IngestVerifyMode::SizeOnly;
    quick.primary_root = base.path().join("quick");
    let result = execute_ingest_plan(
        "quick".into(),
        &quick,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert!(result.result.partial_verified_sources.is_empty());
}

#[test]
fn planned_folders_include_files_beyond_the_preview_limit() {
    let base = tempfile::tempdir().unwrap();
    let (mut scan, req) = browse_fixture(base.path());
    let original = scan.files[0].clone();
    scan.files = (0..305)
        .map(|i| {
            let mut f = original.clone();
            f.relative_path = format!("{i}.JPG");
            f.stem = i.to_string();
            f.pair_key = i.to_string();
            f
        })
        .collect();
    let plan = build_ingest_plan("p".into(), &scan, req).unwrap();
    assert_eq!(plan.summary.preview_items.len(), 300);
    let folder = &plan.summary.planned_folders[0];
    assert_eq!(folder.file_count, 305);
    assert_eq!(plan.files_in("primary", &folder.relative_dir).len(), 305);
    assert!(plan.files_in("secondary", &folder.relative_dir).is_empty());
}

#[test]
fn list_ingest_directory_entries_blocks_traversal_and_symlinks() {
    use super::browse::list_ingest_directory_entries as list;
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("dest");
    fs::create_dir_all(root.join("z/sub")).unwrap();
    for name in ["a.jpg", "Thumbs.db", ".DS_Store", ".cadris-part-1"] {
        fs::write(root.join(name), b"test").unwrap();
    }
    for invalid in ["..", "z/../sub", "/etc", "a\\b", "bad\nname", "C:/temp"] {
        assert!(list(&root, invalid).is_err());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(base.path(), root.join("link")).unwrap();
    #[cfg(windows)]
    let _ = std::os::windows::fs::symlink_dir(base.path(), root.join("link"));
    if root.join("link").exists() {
        assert!(list(&root, "link").is_err());
    }
    let entries = list(&root, "").unwrap().entries;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "z");
    assert!(entries[1].is_photo);
    assert!(!list(&root, "planned").unwrap().exists);
}

#[test]
fn create_ingest_subfolder_sanitizes_and_rejects_existing_targets() {
    use super::browse::create_ingest_subfolder as create;
    let base = tempfile::tempdir().unwrap();
    let root = base.path();
    for bad in [
        "",
        " ",
        "CON",
        "NUL.txt",
        "../outside",
        "a/b",
        "a\\b",
        ".cadris",
    ] {
        assert!(create(root, "", bad).is_err());
    }
    assert_eq!(create(root, "", "相片 1").unwrap(), "相片 1");
    assert!(create(root, "", "相片 1").is_err());
    assert_eq!(create(root, "相片 1", "精選").unwrap(), "相片 1/精選");
    assert!(create(root, "../", "unsafe").is_err());
}

#[test]
fn browse_permissions_follow_scan_and_current_listing() {
    use super::browse::ListingAccess;
    let base = tempfile::tempdir().unwrap();
    let (scan, _) = browse_fixture(base.path());
    let state = super::IngestState::default();
    let root = base.path();
    let file = root.join("source/DCIM/1.JPG");
    assert!(state.preview_path(&file).is_err());
    let mut scan = scan;
    scan.scan_id = state.reserve_scan();
    state.store_scan(scan);
    assert_eq!(
        state.preview_path(&file).unwrap(),
        file.canonicalize().unwrap()
    );
    assert!(state.preview_path(&root.join("source/DCIM/1.XMP")).is_err());
    assert!(state.check_destination(root, "").is_err());
    for dir in ["source/DCIM", ""] {
        *state.listing.lock().unwrap() = Some(ListingAccess {
            token: "test".into(),
            root: root.into(),
            relative_dir: dir.into(),
            files: Default::default(),
        });
        assert_eq!(state.check_destination(root, dir).is_ok(), dir.is_empty());
    }
    state.reserve_scan();
    assert!(state.preview_path(&file).is_err());
    assert!(state.check_destination(root, "").is_err());
}

#[test]
fn new_media_and_changed_inventory_block_both_eject_paths() {
    let base = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(base.path());
    req.auto_eject = false;
    let plan = build_ingest_plan("p".into(), &scan, req.clone()).unwrap();
    let root = base.path().join("source");
    assert!(super::planner::check_inventory(&plan.inventory, "a", &root).is_ok());
    fs::write(root.join("DCIM/3.JPG"), b"new").unwrap();
    let job =
        execute_ingest_plan("new".into(), &plan, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert!(!job.result.warnings.is_empty());
    assert!(job.result.safe_to_eject_sources.is_empty());
    req.excluded_keys = vec!["a::DCIM/2.JPG".into()];
    req.primary_destination = base.path().join("other").to_string_lossy().into_owned();
    let partial = build_ingest_plan("partial".into(), &scan, req).unwrap();
    let job = execute_ingest_plan(
        "changed".into(),
        &partial,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert!(job.result.partial_verified_sources.is_empty());
    fs::remove_file(root.join("DCIM/3.JPG")).unwrap();
    fs::write(root.join("DCIM/1.JPG"), b"changed").unwrap();
    assert!(super::planner::check_inventory(&plan.inventory, "a", &root).is_err());
    let report = base.path().join("report.md");
    export_ingest_report(&job, "markdown", report.to_str().unwrap()).unwrap();
    let md = fs::read_to_string(report).unwrap();
    assert!(md.contains("切勿格式化") && md.contains("1 檔未納入"));
}

#[test]
fn unresolved_primary_ledger_failure_survives_secondary_retry() {
    let base = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(base.path());
    req.auto_eject = false;
    let primary = base.path().join("dest");
    let other = base.path().join("other");
    fs::create_dir(&primary).unwrap();
    fs::write(primary.join(".cadris"), b"block").unwrap();
    fs::write(&other, b"block").unwrap();
    req.secondary_destination = Some(other.to_string_lossy().into_owned());
    let plan = build_ingest_plan("p".into(), &scan, req).unwrap();
    let job = execute_ingest_plan(
        "unlogged".into(),
        &plan,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert!(!job.result.failed_entries.is_empty());
    fs::remove_file(other).unwrap();
    let retried = retry_failed_entries(&job, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert!(retried.result.failed_entries.is_empty());
    assert!(retried.result.warnings.iter().any(|s| s.contains("帳本")));
    assert!(retried.result.safe_to_eject_sources.is_empty());
}

#[test]
fn converging_pair_targets_are_rejected_before_copy() {
    let base = tempfile::tempdir().unwrap();
    let (mut scan, req) = browse_fixture(base.path());
    let mut extra = scan
        .files
        .iter()
        .find(|f| f.relative_path == "DCIM/1.JPG")
        .unwrap()
        .clone();
    extra.relative_path = "DCIM/1.jpg".into();
    extra.extension = "jpg".into();
    scan.files.push(extra);
    assert!(build_ingest_plan("dup".into(), &scan, req)
        .unwrap_err()
        .contains("同組檔案"));
}

#[cfg(unix)]
#[test]
fn destination_link_never_creates_a_directory_outside_the_target() {
    let base = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(base.path());
    req.auto_eject = false;
    req.folder_mode = IngestFolderMode::Custom;
    req.custom_folder_template = "album/child".into();
    let root = base.path().join("dest");
    fs::create_dir(&root).unwrap();
    let plan = build_ingest_plan("p".into(), &scan, req).unwrap();
    std::os::unix::fs::symlink(base.path().join("source"), root.join("album")).unwrap();
    let job =
        execute_ingest_plan("link".into(), &plan, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert!(!job.result.failed_entries.is_empty());
    assert!(!base.path().join("source/child").exists());
    assert!(job.result.safe_to_eject_sources.is_empty());
}

#[test]
fn active_job_is_exclusive_and_released_on_error() {
    use std::sync::atomic::Ordering;
    let state = super::IngestState::default();
    let attempt = || -> Result<(), String> {
        let job = state.begin_active_job()?;
        assert!(state.begin_active_job().is_err());
        assert!(state.cancel_active_job());
        assert!(job.cancel.load(Ordering::Relaxed));
        Err("stopped".into())
    };
    assert!(attempt().is_err());
    assert!(!state.busy());
    assert!(state.begin_active_job().is_ok());
}

#[test]
fn existing_ledger_is_preserved_even_if_it_changes_after_the_preview() {
    let base = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(base.path());
    req.auto_eject = false;
    let plan = build_ingest_plan("plan".into(), &scan, req.clone()).unwrap();
    let logs = base.path().join("dest/.cadris/ingest-logs");
    fs::create_dir_all(&logs).unwrap();
    let ledger = logs.join("ledger.json");
    fs::write(&ledger, b"truncated").unwrap();
    let job =
        execute_ingest_plan("job".into(), &plan, Arc::new(AtomicBool::new(false)), None).unwrap();
    assert!(job.result.safe_to_eject_sources.is_empty());
    assert!(!job.result.warnings.is_empty());
    assert_eq!(fs::read(&ledger).unwrap(), b"truncated");
    assert!(build_ingest_plan("broken".into(), &scan, req.clone()).is_err());
    fs::write(&ledger, br#"{"version":99,"maxSeq":30,"entries":{}}"#).unwrap();
    assert!(build_ingest_plan("future".into(), &scan, req).is_err());
}

#[test]
#[ignore = "10,000 synthetic files, two cards and two read-back destinations"]
fn dual_card_stress() {
    run_dual_card_stress(false);
}

#[test]
#[ignore = "10,000 synthetic files with persisted recovery"]
fn dual_card_recovery_stress() {
    run_dual_card_stress(true);
}

fn run_dual_card_stress(restart: bool) {
    use super::recovery::Store;
    use std::time::Instant;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let sources: Vec<_> = ["A", "B"]
        .into_iter()
        .map(|id| IngestSourceInput {
            id: id.into(),
            label: id.into(),
            path: root.join(id).to_string_lossy().into_owned(),
            removable: true,
            offset_seconds: 2,
        })
        .collect();
    let mut hashes = HashMap::new();
    for card in &sources {
        for index in 0..1250 {
            let when = if index % 2 == 0 {
                "2026:12:16 23:59:59"
            } else {
                "2026:12:15 10:00:00"
            };
            for ext in ["ARW", "JPG", "XMP", "MP4"] {
                let name = format!("DCIM/{}/IMG_{index:04}.{ext}", index / 500);
                let path = Path::new(&card.path).join(&name);
                let mut data = if ext == "JPG" {
                    minimal_jpeg_with_exif(when, "42")
                } else {
                    vec![42; 4096]
                };
                data.extend_from_slice(format!("{}:{name}", card.id).as_bytes());
                write_test_file(&path, &data, 1_797_429_600);
                hashes.insert(path, blake3::hash(&data).to_hex().to_string());
            }
        }
    }
    let started = Instant::now();
    let (scan, summary) = scan_sources("stress".into(), &sources).unwrap();
    assert_eq!(summary.total_files, 10000);
    eprintln!("scan {:?}", started.elapsed());
    let mut req: IngestPlanRequest = serde_json::from_value(serde_json::json!({
      "scanId":"stress","sources":sources,"primaryDestination":root.join("main"),
      "secondaryDestination":root.join("mirror"),"renameMode":"timestampSeq",
      "folderMode":"date","extCase":"keep","verifyMode":"readBack","autoEject":false
    }))
    .unwrap();
    let start = Instant::now();
    let plan = build_ingest_plan("full".into(), &scan, req.clone()).unwrap();
    assert_eq!(plan.items.len(), 10000);
    assert_eq!(plan.summary.preview_items.len(), 300);
    assert_eq!(plan.files_in("primary", "2026-12-17").len(), 5000);
    eprintln!("plan {:?}", start.elapsed());
    let start = Instant::now();
    let state = root.join("state");
    let store = Store::open(state.clone()).unwrap();
    let _lock = store.lock().unwrap();
    for name in ["main", "mirror", "partial", "backup"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let mut job = if restart {
        let tracked = store.begin("ingest-full", &plan).unwrap();
        execute_ingest_plan(
            "ingest-full".into(),
            &tracked,
            Arc::new(AtomicBool::new(false)),
            None,
        )
        .unwrap()
    } else {
        execute_ingest_plan("full".into(), &plan, Arc::new(AtomicBool::new(false)), None).unwrap()
    };
    if restart {
        store.finish(&mut job);
        assert!(
            store.list().unwrap().is_empty(),
            "{:?}",
            job.result.warnings
        );
    }
    if restart {
        use super::history::{audit, Check};
        let a = Instant::now();
        let req = Check {
            id: "ingest-full".into(),
            role: "secondary".into(),
            source: "replica".into(),
            ..Default::default()
        };
        let flag = AtomicBool::new(false);
        let run = |key: Option<&str>| audit(&store, None, &req, key, &flag, |_| {}).unwrap();
        assert_eq!(run(None).verified, 10000);
        let stamp = || {
            root.join("main")
                .join(&plan.items[0].target_relative)
                .metadata()
                .unwrap()
                .modified()
                .unwrap()
        };
        let start_time = stamp();
        for item in &plan.items[..2] {
            fs::remove_file(root.join("mirror").join(&item.target_relative)).unwrap();
        }
        let diff = run(None);
        assert_eq!((diff.verified, diff.repairable), (9998, 2));
        let after = run(Some(&diff.token));
        assert_eq!((after.repaired, after.verified), (2, 10000));
        assert_eq!(stamp(), start_time);
        eprintln!(
            "mirror verification {:?}, wrote {} bytes",
            a.elapsed(),
            diff.required
        );
    }
    eprintln!(
        "full write and ReadBack {:?}, failed {}",
        start.elapsed(),
        job.result.failed_entries.len()
    );
    assert_eq!(job.result.verified_files, 10000);
    assert_eq!(job.result.safe_to_eject_sources.len(), 2);
    for item in &plan.items {
        for dest in ["main", "mirror"] {
            assert_eq!(
                crate::core::paths::file_blake3_hex(&root.join(dest).join(&item.target_relative))
                    .unwrap(),
                hashes[&item.source_path]
            );
        }
    }
    let start = Instant::now();
    let again = build_ingest_plan("again".into(), &scan, req.clone()).unwrap();
    assert_eq!(again.summary.skipped_ledger_count, 10000);
    assert!(again.items.is_empty());
    eprintln!("ledger replay {:?}", start.elapsed());
    req.primary_destination = root.join("partial").to_string_lossy().into_owned();
    req.secondary_destination = Some(root.join("backup").to_string_lossy().into_owned());
    req.date_filter = Some(super::types::IngestDateFilter::SpecificDate {
        date: "2026-12-17".into(),
    });
    req.excluded_keys = vec!["A::DCIM/0/IMG_0000.JPG".into()];
    let partial = build_ingest_plan("partial".into(), &scan, req).unwrap();
    assert_eq!(partial.items.len(), 4996);
    assert_eq!(partial.summary.excluded_manual_count, 4);
    let cancelled = execute_ingest_plan(
        "cancel".into(),
        &partial,
        Arc::new(AtomicBool::new(true)),
        None,
    )
    .unwrap();
    assert!(cancelled.result.cancelled);
    assert!(cancelled.result.safe_to_eject_sources.is_empty());
    assert!(cancelled.result.partial_verified_sources.is_empty());
    fs::write(root.join("backup/2026-12-17"), b"blocked").unwrap();
    let id = "ingest-failed";
    let tracked = restart.then(|| store.begin(id, &partial).unwrap());
    let failed = execute_ingest_plan(
        id.into(),
        tracked.as_ref().unwrap_or(&partial),
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap();
    assert_eq!(failed.result.failed_entries.len(), 4996);
    assert!(failed.result.partial_verified_sources.is_empty());
    let mtimes: Vec<_> = partial
        .items
        .iter()
        .map(|i| {
            root.join("partial")
                .join(&i.target_relative)
                .metadata()
                .unwrap()
                .modified()
                .unwrap()
        })
        .collect();
    fs::remove_file(root.join("backup/2026-12-17")).unwrap();
    let start = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let recovered = if restart {
        drop(tracked);
        drop(failed);
        drop(_lock);
        drop(store);
        let store = Store::open(state).unwrap();
        let _lock = store.lock().unwrap();
        let p = store.preview(id, &cancel).unwrap();
        assert_eq!(p.targets[0].verified, 4996);
        assert_eq!(p.targets[1].pending, 4996);
        assert!(p.targets[1].rows.iter().all(|row| row.status == "failed"));
        let done = store.resume(id, &p.token, cancel, None).unwrap();
        assert!(
            store.list().unwrap().is_empty(),
            "{:?}",
            done.result.warnings
        );
        assert_eq!(done.result.destinations[0].copied_bytes, 0);
        done
    } else {
        retry_failed_entries(&failed, cancel, None).unwrap()
    };
    eprintln!("retry {:?}", start.elapsed());
    assert_eq!(recovered.result.verified_files, 4996);
    assert_eq!(recovered.result.partial_verified_sources["A"], 2504);
    assert_eq!(recovered.result.partial_verified_sources["B"], 2500);
    assert!(recovered.result.safe_to_eject_sources.is_empty());
    for (i, item) in partial.items.iter().enumerate() {
        assert_eq!(
            root.join("partial")
                .join(&item.target_relative)
                .metadata()
                .unwrap()
                .modified()
                .unwrap(),
            mtimes[i]
        );
        assert!(!item.source_relative.ends_with("0000.JPG") || item.source_id != "A");
        for dest in ["partial", "backup"] {
            assert_eq!(
                crate::core::paths::file_blake3_hex(&root.join(dest).join(&item.target_relative))
                    .unwrap(),
                hashes[&item.source_path]
            );
        }
    }
    for (path, hash) in hashes {
        assert_eq!(crate::core::paths::file_blake3_hex(&path).unwrap(), hash);
    }
    eprintln!(
        "total including independent verification {:?}",
        started.elapsed()
    );
}

#[test]
fn burst_collision_preserves_each_pair_name() {
    let base = tempfile::tempdir().unwrap();
    let (mut scan, mut req) = browse_fixture(base.path());
    req.rename_mode = IngestRenameMode::TimestampSubsec;
    req.auto_eject = false;
    let pair: Vec<_> = scan
        .files
        .iter()
        .filter(|i| i.relative_path == "DCIM/1.JPG" || i.relative_path == "DCIM/1.ARW")
        .cloned()
        .collect();
    scan.files.clear();
    for index in 0..512 {
        for mut f in pair.clone() {
            f.relative_path = format!("DCIM/{index}.{}", f.extension);
            f.pair_key = index.to_string();
            f.stem = index.to_string();
            scan.files.push(f);
        }
    }
    let start = std::time::Instant::now();
    let plan = build_ingest_plan("burst".into(), &scan, req).unwrap();
    eprintln!(
        "512 identical timestamps, 1024 files: {:?}",
        start.elapsed()
    );
    let targets: std::collections::HashSet<_> =
        plan.items.iter().map(|i| &i.target_relative).collect();
    assert_eq!(targets.len(), 1024);
    assert_eq!(plan.items.iter().filter(|i| !i.conflict_renamed).count(), 2);
    for pair in plan.items.as_chunks::<2>().0 {
        assert_eq!(
            Path::new(&pair[0].target_relative).file_stem(),
            Path::new(&pair[1].target_relative).file_stem()
        );
    }
}

fn recovery_fixture(root: &Path) -> super::planner::BuiltIngestPlan {
    let (scan, mut req) = browse_fixture(root);
    fs::create_dir_all(root.join("dest")).unwrap();
    fs::create_dir_all(root.join("mirror")).unwrap();
    req.secondary_destination = Some(root.join("mirror").to_string_lossy().into_owned());
    req.excluded_keys = vec!["a::DCIM/2.JPG".into()];
    req.rename_mode = IngestRenameMode::TimestampSeq;
    req.start_seq = 41;
    build_ingest_plan("p".into(), &scan, req).unwrap()
}

#[test]
fn recovery_across_processes_preserves_selection_and_names() {
    use super::recovery::Store;
    const ID: &str = "ingest-restart";
    const CHILD: &str = "CADRIS_RECOVERY_CHILD_ROOT";
    if let Some(path) = std::env::var_os(CHILD) {
        let root = PathBuf::from(path);
        assert!(root.starts_with(std::env::temp_dir()) && root.join("fixture").is_file());
        let plan = recovery_fixture(&root);
        let store = Store::open(root.join("state")).unwrap();
        let _lock = store.lock().unwrap();
        let recorded = store.begin(ID, &plan).unwrap();
        // Materialize only the first side. Exit before any receipt or ledger update.
        for item in recorded.items {
            let target = root.join("dest").join(&item.target_relative);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(&item.source_path, &target).unwrap();
        }
        return;
    }
    let base = tempfile::tempdir().unwrap();
    let root = base.path();
    fs::write(root.join("fixture"), []).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "core::ingest::tests::recovery_across_processes_preserves_selection_and_names",
        ])
        .env(CHILD, root)
        .status()
        .unwrap();
    assert!(status.success());
    let store = Store::open(root.join("state")).unwrap();
    let _lock = store.lock().unwrap();
    assert!(store.lock().is_err());
    let jobs = store.list().unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].excluded, 1);
    let cancel = Arc::new(AtomicBool::new(false));
    let preview = store.preview(ID, &cancel).unwrap();
    assert!(preview.can_resume);
    assert_eq!(preview.targets[0].verified, 3);
    assert_eq!(preview.targets[1].pending, 3);
    let mut times = vec![];
    for row in &preview.targets[0].rows {
        assert!(row.target.contains("0041"));
        let target = root.join("dest").join(&row.target);
        times.push(target.metadata().unwrap().modified().unwrap());
    }
    let job = store
        .resume(ID, &preview.token, cancel.clone(), None)
        .unwrap();
    assert!(job.result.failed_entries.is_empty());
    assert_eq!(job.result.verified_files, 3);
    assert_eq!(job.result.partial_verified_sources["a"], 1);
    assert!(
        job.result.safe_to_eject_sources.is_empty() && job.result.auto_ejected_sources.is_empty()
    );
    for (idx, row) in preview.targets[0].rows.iter().enumerate() {
        let primary = root.join("dest").join(&row.target);
        assert_eq!(primary.metadata().unwrap().modified().unwrap(), times[idx]);
        assert_eq!(
            fs::read(primary).unwrap(),
            fs::read(root.join("mirror").join(&row.target)).unwrap()
        );
    }
    for role in ["dest", "mirror"] {
        assert!(!root.join(role).join("2026-12-15").exists());
        assert_eq!(
            super::planner::load_destination_ledger(&root.join(role))
                .unwrap()
                .entries
                .len(),
            3
        );
    }
    assert!(store.list().unwrap().is_empty());
    assert!(store.resume(ID, &preview.token, cancel, None).is_err());
    let report = root.join("recovered.md");
    let mhl = root.join("recovered.mhl");
    export_ingest_report(&job, "markdown", report.to_str().unwrap()).unwrap();
    let md = fs::read_to_string(report).unwrap();
    assert!(md.contains("1 檔未納入") && md.contains("切勿格式化"));
    let exported = export_ingest_report(&job, "mhl", mhl.to_str().unwrap()).unwrap();
    assert_eq!(exported.entry_count, 3);
    let hashes = fs::read_to_string(mhl).unwrap();
    for row in &preview.targets[0].rows {
        let hash =
            crate::core::paths::file_blake3_hex(&root.join("dest").join(&row.target)).unwrap();
        assert!(hashes.contains(&hash));
    }
}

#[test]
fn recovery_catches_missing_swapped_or_modified_media_and_conflicts() {
    use super::recovery::Store;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let plan = recovery_fixture(root);
    let store = Store::open(root.join("state")).unwrap();
    let id = "ingest-1";
    drop(store.begin(id, &plan).unwrap());
    let cancel = Arc::new(AtomicBool::new(false));
    assert!(store.preview("../ingest-1", &cancel).is_err());
    assert!(store.preview(id, &AtomicBool::new(true)).is_err());
    let p = store.preview(id, &cancel).unwrap();
    assert_eq!(p.targets[0].pending, 3);
    let mirror = root.join("mirror");
    let detached = root.join("elsewhere");
    fs::rename(&mirror, &detached).unwrap();
    assert!(store.resume(id, &p.token, cancel.clone(), None).is_err());
    assert!(!mirror.exists());
    fs::create_dir(&mirror).unwrap();
    assert!(store.preview(id, &cancel).is_err());
    fs::remove_dir(&mirror).unwrap();
    fs::rename(detached, &mirror).unwrap();
    let item = &plan.items[0];
    let target = mirror.join(&item.target_relative);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    let changed = vec![1; item.size as usize];
    fs::write(&target, &changed).unwrap();
    let conflict = store.preview(id, &cancel).unwrap();
    assert!(!conflict.can_resume);
    assert_eq!(conflict.targets[1].conflicts, 1);
    assert!(store.resume(id, &p.token, cancel.clone(), None).is_err());
    assert_eq!(fs::read(&target).unwrap(), changed);
    fs::copy(&item.source_path, &target).unwrap();
    assert!(store.resume(id, &p.token, cancel.clone(), None).is_err());
    write_test_file(&item.source_path, &changed, item.modified_at);
    assert!(store.preview(id, &cancel).is_err());
    store.forget(id).unwrap();
    assert!(target.is_file() && store.list().unwrap().is_empty());
}

#[test]
fn recovery_finishes_unlogged_writes_and_retains_broken_records() {
    use super::recovery::Store;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let plan = recovery_fixture(root);
    let dir = root.join("state");
    let store = Store::open(dir.clone()).unwrap();
    let id = "ingest-2";
    let cancel = Arc::new(AtomicBool::new(false));
    let recorded = store.begin(id, &plan).unwrap();
    recorded
        .journal
        .as_ref()
        .unwrap()
        .record(0, false, false, false, true);
    drop(recorded);
    assert_eq!(
        store.preview(id, &cancel).unwrap().targets[1].rows[0].status,
        "failed"
    );
    for item in &plan.items {
        for dest in ["dest", "mirror"] {
            let target = root.join(dest).join(&item.target_relative);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(&item.source_path, target).unwrap();
        }
    }
    let preview = store.preview(id, &cancel).unwrap();
    assert!(preview
        .targets
        .iter()
        .all(|t| t.pending == 0 && t.verified == 3));
    let done = store
        .resume(id, &preview.token, cancel.clone(), None)
        .unwrap();
    assert_eq!(done.result.verified_files, 3);
    assert_eq!(done.result.destinations[0].copied_bytes, 0);
    assert!(store.list().unwrap().is_empty());
    assert!(store.begin(id, &plan).is_err());
    let id = "ingest-3";
    drop(store.begin(id, &plan).unwrap());
    let file = dir.join("ingest-3.pending");
    let mut snapshot: serde_json::Value =
        serde_json::from_slice(&fs::read(&file).unwrap()[32..]).unwrap();
    snapshot["version"] = serde_json::json!(999);
    let payload = serde_json::to_vec(&snapshot).unwrap();
    let bytes = [blake3::hash(&payload).as_bytes().as_slice(), &payload].concat();
    for damaged in [bytes, b"truncated".to_vec()] {
        fs::write(&file, &damaged).unwrap();
        assert!(store.list().unwrap()[0].error.is_some());
        assert!(store.preview(id, &cancel).is_err());
        assert_eq!(fs::read(&file).unwrap(), damaged);
    }
}

#[test]
fn recovery_handles_cancel_and_failed_mirror_from_real_engine() {
    use super::recovery::Store;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let plan = recovery_fixture(root);
    let dir = root.join("state");
    let id = "ingest-engine";
    let store = Store::open(dir.clone()).unwrap();
    let cancelled = Arc::new(AtomicBool::new(true));
    let tracked = store.begin(id, &plan).unwrap();
    let mut job = execute_ingest_plan(id.into(), &tracked, cancelled, None).unwrap();
    store.finish(&mut job);
    assert!(job.result.cancelled && job.result.safe_to_eject_sources.is_empty());
    drop(tracked);
    let cancel = Arc::new(AtomicBool::new(false));
    let p = store.preview(id, &cancel).unwrap();
    assert!(p.targets.iter().all(|t| t.pending == 3));
    store.forget(id).unwrap();

    let tracked = store.begin(id, &plan).unwrap();
    let mirror = root.join("mirror");
    let blocked = mirror
        .join(&plan.items[0].target_relative)
        .parent()
        .unwrap()
        .to_owned();
    assert_eq!(blocked.parent().unwrap(), mirror);
    fs::write(&blocked, b"blocked").unwrap();
    let mut job = execute_ingest_plan(id.into(), &tracked, cancel.clone(), None).unwrap();
    drop(tracked);
    store.finish(&mut job);
    assert_eq!(job.result.failed_entries.len(), 3);
    assert!(job.result.safe_to_eject_sources.is_empty());
    fs::remove_file(blocked).unwrap();
    let store = Store::open(dir).unwrap();
    let p = store.preview(id, &cancel).unwrap();
    assert_eq!(p.targets[0].verified, 3);
    assert_eq!(p.targets[0].space.required_bytes, 0);
    assert!(p.targets[1].rows.iter().all(|r| r.status == "failed"));
    let done = store.resume(id, &p.token, cancel, None).unwrap();
    assert_eq!(done.result.verified_files, 3);
    assert_eq!(done.result.destinations[0].copied_bytes, 0);
    assert!(
        done.result.warnings.is_empty(),
        "{:?}",
        done.result.warnings
    );
    assert!(store.list().unwrap().is_empty());
    for item in &plan.items {
        for role in ["dest", "mirror"] {
            assert_eq!(
                fs::read(root.join(role).join(&item.target_relative)).unwrap(),
                fs::read(&item.source_path).unwrap()
            );
        }
    }
}

#[test]
fn recovery_rebuilds_two_cards_beyond_preview_and_survives_another_interruption() {
    use super::recovery::Store;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sources: Vec<_> = ["A", "B"]
        .into_iter()
        .map(|id| {
            let path = root.join(id);
            for i in 0..200 {
                write_test_file(
                    &path.join(format!("DCIM/{i}.ARW")),
                    format!("{id}:{i}").as_bytes(),
                    1_797_429_600,
                );
            }
            IngestSourceInput {
                id: id.into(),
                label: id.into(),
                path: path.to_string_lossy().into_owned(),
                removable: true,
                offset_seconds: 0,
            }
        })
        .collect();
    let (scan, _) = scan_sources("scan".into(), &sources).unwrap();
    let req = serde_json::from_value(serde_json::json!({
        "scanId":"scan","sources":sources,"primaryDestination":root.join("dest"),
        "secondaryDestination":root.join("mirror"),"renameMode":"timestampSeq",
        "folderMode":"date","extCase":"keep","verifyMode":"readBack","autoEject":true
    }))
    .unwrap();
    for folder in ["dest", "mirror"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    let plan = build_ingest_plan("p".into(), &scan, req).unwrap();
    assert_eq!(plan.summary.preview_items.len(), 300);
    let dir = root.join("state");
    let id = "ingest-multi";
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let store = Store::open(dir.clone()).unwrap();
        let tracked = store.begin(id, &plan).unwrap();
        assert!(store.begin(id, &plan).is_err());
        for (i, item) in tracked.items.iter().enumerate() {
            let role = if i % 2 == 0 { "dest" } else { "mirror" };
            let target = root.join(role).join(&item.target_relative);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(&item.source_path, target).unwrap();
            tracked
                .journal
                .as_ref()
                .unwrap()
                .record(i, i % 2 == 0, i % 2 == 1, false, false);
        }
    }
    let store = Store::open(dir).unwrap();
    let p = store.preview(id, &cancel).unwrap();
    assert!(p
        .targets
        .iter()
        .all(|t| t.verified == 200 && t.pending == 200 && t.rows.len() == 400));
    let lost = root.join("dest").join(&plan.items[0].target_relative);
    fs::remove_file(&lost).unwrap();
    assert!(store.resume(id, &p.token, cancel.clone(), None).is_err());
    assert!(!lost.exists());
    let preview = store.preview(id, &cancel).unwrap();
    assert_eq!(preview.targets[0].rows[0].status, "missing");
    let done = store.resume(id, &preview.token, cancel, None).unwrap();
    assert_eq!(done.result.verified_files, 400);
    assert!(done.result.auto_ejected_sources.is_empty());
    assert!(store.list().unwrap().is_empty());
    for (role, result) in ["dest", "mirror"]
        .into_iter()
        .zip(&done.result.destinations)
    {
        assert_eq!(result.verified_files, 400);
        for item in &plan.items {
            assert_eq!(
                fs::read(root.join(role).join(&item.target_relative)).unwrap(),
                fs::read(&item.source_path).unwrap()
            );
        }
    }
}

#[test]
fn recovery_counts_both_writes_against_shared_free_space() {
    let temp = tempfile::tempdir().unwrap();
    let plan = recovery_fixture(temp.path());
    let [mut a, mut b]: [_; 2] = plan.summary.spaces.try_into().unwrap();
    for space in [&mut a, &mut b] {
        space.available_bytes = Some(1000);
        space.required_bytes = 500;
        assert!(super::planner::space_sufficient(1000, 500));
    }
    super::recovery::check_combined_space(&mut a, &mut b);
    assert!(!a.sufficient && !b.sufficient);
    assert!(!super::planner::space_sufficient(u64::MAX, u64::MAX));
}

#[test]
fn recovery_cancels_during_a_single_file_hash() {
    use std::cell::Cell;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("video.mp4");
    fs::write(&path, vec![3; 256 * 1024]).unwrap();
    let calls = Cell::new(0);
    let result = crate::core::paths::file_blake3_hex_checked(&path, || {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    });
    assert_eq!(result.unwrap_err(), "cancelled");
    assert_eq!(calls.get(), 2);
}

#[test]
fn manual_eject_rechecks_proofs_and_rejects_changed_mirror() {
    let tmp = tempfile::tempdir().unwrap();
    let (scan, mut req) = browse_fixture(tmp.path());
    req.auto_eject = false;
    let mirror = tmp.path().join("secondary");
    req.secondary_destination = Some(mirror.to_string_lossy().into_owned());
    let plan = build_ingest_plan("test".into(), &scan, req).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let job = execute_ingest_plan("recheck".into(), &plan, cancel.clone(), None).unwrap();
    assert!(job.result.failed_entries.is_empty());
    super::engine::recheck_eject(&job, "a", &cancel).unwrap();
    assert!(super::engine::recheck_eject(&job, "a", &AtomicBool::new(true)).is_err());
    fs::write(mirror.join(&plan.items[0].target_relative), b"changed").unwrap();
    assert!(super::engine::recheck_eject(&job, "a", &cancel).is_err());
}

#[test]
fn handoff_archive_restores_only_verified_missing_files() {
    use super::{
        history::{audit, Check},
        recovery::Store,
    };
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("stores");
    let id = "ingest-archived";
    let plan = recovery_fixture(temp.path());
    let store = Store::open(dir.clone()).unwrap();
    let tracked = store.begin(id, &plan).unwrap();
    let pending = dir.join(format!("{id}.pending"));
    let snapshot = fs::read(&pending).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let mut job = execute_ingest_plan(id.into(), &tracked, cancel.clone(), None).unwrap();
    store.finish(&mut job);
    assert!(!pending.exists());
    fs::write(&pending, &snapshot).unwrap();
    assert!(store.preview(id, &cancel).is_err());
    assert!(
        store.list().unwrap().is_empty(),
        "{:?}",
        job.result.warnings
    );
    let second = temp.path().join("second");
    fs::create_dir(&second).unwrap();
    let later = store
        .begin("ingest-later", &recovery_fixture(&second))
        .unwrap();
    let mut other =
        execute_ingest_plan("ingest-later".into(), &later, cancel.clone(), None).unwrap();
    store.finish(&mut other);
    drop(store);
    let store = Store::open(dir).unwrap();
    assert_eq!(store.records().unwrap().len(), 2);
    let primary = plan.primary_root.join(&plan.items[0].target_relative);
    let before = primary.metadata().unwrap().modified().unwrap();
    let mirror = plan.secondary_root.as_ref().unwrap();
    let req = Check {
        id: id.into(),
        role: "secondary".into(),
        source: "replica".into(),
        ..Default::default()
    };
    let run = |r: &Check, key: Option<&str>| audit(&store, None, r, key, &cancel, |_| {});
    let first = run(&req, None).unwrap();
    assert_eq!((first.verified, first.excluded), (3, 1));
    for item in &plan.items[..2] {
        fs::remove_file(mirror.join(&item.target_relative)).unwrap();
    }
    let conflict = mirror.join(&plan.items[2].target_relative);
    let mut bytes = fs::read(&conflict).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 1;
    let stamp = conflict.metadata().unwrap().modified().unwrap();
    fs::write(&conflict, &bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(&conflict)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    let p = run(&req, None).unwrap();
    assert_eq!((p.repairable, p.missing, p.conflicts), (2, 2, 1));
    let offline = temp.path().join("offline");
    fs::rename(mirror, &offline).unwrap();
    fs::create_dir(mirror).unwrap();
    assert!(run(&req, Some(&p.token)).is_err());
    assert_eq!(run(&req, None).unwrap().repairable, 0);
    fs::remove_dir(mirror).unwrap();
    fs::rename(offline, mirror).unwrap();
    let path = mirror.join(&plan.items[0].target_relative);
    fs::write(&path, b"late").unwrap();
    assert!(run(&req, Some(&p.token)).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"late");
    fs::remove_file(path).unwrap();
    let exported = temp.path().join("audit.cadris-check");
    store.export_checklist(id, &exported).unwrap();
    assert!(!fs::read_to_string(&exported)
        .unwrap()
        .contains("source_relative"));
    let contents = fs::read_to_string(&exported).unwrap();
    let (_, json) = contents.split_once('\n').unwrap();
    let redacted: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(redacted["sources"], serde_json::json!([]));
    assert!(redacted.get("selection").is_none());
    for target in redacted["targets"].as_array().unwrap() {
        assert_eq!(target["root"], "");
        assert!(target["identity"].is_null());
        assert!(target["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item.get("source").is_none() && item.get("other").is_none()));
    }
    let mut ext = Check {
        imported: Some(exported.to_string_lossy().into_owned()),
        secondary: mirror.to_string_lossy().into_owned(),
        ..req.clone()
    };
    assert!(run(&ext, None).is_err());
    ext.source.clear();
    assert_eq!(run(&ext, None).unwrap().missing, 2);
    let p = run(&req, None).unwrap();
    let done = run(&req, Some(&p.token)).unwrap();
    assert_eq!((done.verified, done.repaired, done.conflicts), (2, 2, 1));
    assert_eq!(primary.metadata().unwrap().modified().unwrap(), before);
    assert_eq!(fs::read(conflict).unwrap(), bytes);
    assert_eq!(run(&req, None).unwrap().repairable, 0);
    let other_req = Check {
        id: "ingest-later".into(),
        ..req.clone()
    };
    assert_eq!(run(&other_req, None).unwrap().verified, 3);
    let fresh = temp.path().join("fresh");
    let new = Check {
        secondary: fresh.to_string_lossy().into_owned(),
        new_copy: true,
        ..req.clone()
    };
    assert_eq!(run(&new, None).unwrap().unchecked, 3);
    fs::create_dir(fresh).unwrap();
    let p = run(&new, None).unwrap();
    assert_eq!(run(&new, Some(&p.token)).unwrap().repaired, 3);
    cancel.store(true, std::sync::atomic::Ordering::Release);
    assert_eq!(run(&req, None).unwrap().unchecked, 3);
}
