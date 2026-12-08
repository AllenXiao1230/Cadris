use crate::{
    core::{
        db::{index_photos, read_decisions, read_indexed_photos, DbState},
        paths::{collect_photos, modified_at, worker_count},
        sync::flush_native_sync_queue,
        thumbnails::{build_thumbnail, THUMBNAIL_POOL},
    },
    models::{IndexedPhoto, Photo, PhotoExif, ScanCandidate, ScanUpdate, ThumbnailVariant},
};
use rayon::{prelude::*, ThreadPool, ThreadPoolBuilder};
use rusqlite::{params, Connection};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, LazyLock,
    },
    thread,
};
use tauri::Emitter;

const SCAN_PROGRESS_STEP: usize = 24;
static WARMUP_GENERATION: AtomicU64 = AtomicU64::new(0);

pub static SCAN_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(6))
        .thread_name(|index| format!("cadris-scan-{index}"))
        .build()
        .expect("建立 Cadris 掃描工作池失敗")
});

fn file_fingerprint_from_file(file: &mut fs::File, size: u64) -> Option<String> {
    const SAMPLE_BYTES: usize = 64 * 1024;
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());
    let mut head = vec![0; SAMPLE_BYTES.min(size as usize)];
    file.read_exact(&mut head).ok()?;
    hasher.update(&head);
    if size > SAMPLE_BYTES as u64 {
        let tail_size = SAMPLE_BYTES.min(size as usize);
        file.seek(SeekFrom::End(-(tail_size as i64))).ok()?;
        let mut tail = vec![0; tail_size];
        file.read_exact(&mut tail).ok()?;
        hasher.update(&tail);
    }
    Some(hasher.finalize().to_hex().to_string())
}

fn metadata_value(exif: &exif::Exif, tag: exif::Tag) -> Option<String> {
    exif.get_field(tag, exif::In::PRIMARY)
        .map(|field| field.display_value().with_unit(exif).to_string())
        .filter(|value| !value.trim().is_empty())
}

fn first_metadata_value(exif: &exif::Exif, tags: &[exif::Tag]) -> Option<String> {
    tags.iter().find_map(|tag| metadata_value(exif, *tag))
}

fn join_metadata_values(values: Vec<Option<String>>, separator: &str) -> Option<String> {
    let mut distinct = Vec::new();
    for value in values.into_iter().flatten() {
        if !distinct
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&value))
        {
            distinct.push(value);
        }
    }
    (!distinct.is_empty()).then(|| distinct.join(separator))
}

fn parse_exif_from_file(file: &mut fs::File) -> PhotoExif {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return PhotoExif::default();
    }
    let Ok(exif) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return PhotoExif::default();
    };
    let aperture = first_metadata_value(&exif, &[exif::Tag::FNumber, exif::Tag::ApertureValue]);
    let shutter = first_metadata_value(
        &exif,
        &[exif::Tag::ExposureTime, exif::Tag::ShutterSpeedValue],
    );
    let iso = first_metadata_value(
        &exif,
        &[
            exif::Tag::PhotographicSensitivity,
            exif::Tag::ISOSpeed,
            exif::Tag::RecommendedExposureIndex,
        ],
    );
    let focal_length = join_metadata_values(
        vec![
            metadata_value(&exif, exif::Tag::FocalLength),
            metadata_value(&exif, exif::Tag::FocalLengthIn35mmFilm)
                .map(|value| format!("{value}（等效）")),
        ],
        " · ",
    );
    let exposure_compensation = metadata_value(&exif, exif::Tag::ExposureBiasValue);
    let dimensions = join_metadata_values(
        vec![
            first_metadata_value(&exif, &[exif::Tag::PixelXDimension, exif::Tag::ImageWidth]),
            first_metadata_value(&exif, &[exif::Tag::PixelYDimension, exif::Tag::ImageLength]),
        ],
        " × ",
    );
    PhotoExif {
        camera: join_metadata_values(
            vec![
                metadata_value(&exif, exif::Tag::Make),
                metadata_value(&exif, exif::Tag::Model),
            ],
            " ",
        ),
        lens: join_metadata_values(
            vec![
                metadata_value(&exif, exif::Tag::LensMake),
                first_metadata_value(&exif, &[exif::Tag::LensModel, exif::Tag::LensSpecification]),
            ],
            " ",
        ),
        captured_at: first_metadata_value(
            &exif,
            &[
                exif::Tag::DateTimeOriginal,
                exif::Tag::DateTimeDigitized,
                exif::Tag::DateTime,
            ],
        ),
        exposure: join_metadata_values(
            vec![
                aperture.clone(),
                shutter,
                iso.clone().map(|value| format!("ISO {value}")),
                focal_length.clone().map(|value| format!("焦段 {value}")),
                exposure_compensation
                    .clone()
                    .map(|value| format!("補償 {value}")),
            ],
            " · ",
        ),
        aperture,
        iso,
        focal_length,
        exposure_compensation,
        dimensions,
        shooting: join_metadata_values(
            vec![
                metadata_value(&exif, exif::Tag::ExposureProgram),
                metadata_value(&exif, exif::Tag::ExposureMode),
                metadata_value(&exif, exif::Tag::MeteringMode),
                metadata_value(&exif, exif::Tag::WhiteBalance),
            ],
            " · ",
        ),
        orientation: metadata_value(&exif, exif::Tag::Orientation),
    }
}

fn fallback_fingerprint(candidate: &ScanCandidate) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(candidate.relative_path.as_bytes());
    hasher.update(&candidate.size.to_le_bytes());
    hasher.update(&candidate.modified_at.to_le_bytes());
    format!("metadata:{}", hasher.finalize().to_hex())
}

fn read_changed_candidate(candidate: &ScanCandidate) -> (String, PhotoExif) {
    let Ok(mut file) = fs::File::open(&candidate.path) else {
        return (fallback_fingerprint(candidate), PhotoExif::default());
    };
    let fingerprint = file_fingerprint_from_file(&mut file, candidate.size)
        .unwrap_or_else(|| fallback_fingerprint(candidate));
    let exif = parse_exif_from_file(&mut file);
    (fingerprint, exif)
}

fn photo_from_exif(
    candidate: &ScanCandidate,
    exif: PhotoExif,
    decisions: &HashMap<String, (String, u8)>,
) -> Photo {
    let (decision, rating) = decisions
        .get(&candidate.relative_path)
        .cloned()
        .unwrap_or_else(|| ("unreviewed".into(), 0));
    Photo {
        name: candidate
            .path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("未命名影像")
            .into(),
        extension: candidate
            .path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_uppercase(),
        path: candidate.path.to_string_lossy().into(),
        relative_path: candidate.relative_path.clone(),
        size: candidate.size,
        modified_at: candidate.modified_at,
        camera: exif.camera,
        lens: exif.lens,
        captured_at: exif.captured_at,
        exposure: exif.exposure,
        aperture: exif.aperture,
        iso: exif.iso,
        focal_length: exif.focal_length,
        exposure_compensation: exif.exposure_compensation,
        dimensions: exif.dimensions,
        shooting: exif.shooting,
        orientation: exif.orientation,
        decision,
        rating,
    }
}

fn photo_from_index(
    root: &Path,
    candidate: &ScanCandidate,
    indexed: &IndexedPhoto,
    decisions: &HashMap<String, (String, u8)>,
) -> Photo {
    let (decision, rating) = decisions
        .get(&candidate.relative_path)
        .cloned()
        .unwrap_or_else(|| ("unreviewed".into(), 0));
    Photo {
        path: root.join(&candidate.relative_path).to_string_lossy().into(),
        relative_path: candidate.relative_path.clone(),
        name: indexed.name.clone(),
        extension: indexed.extension.clone(),
        size: candidate.size,
        modified_at: candidate.modified_at,
        camera: indexed.camera.clone(),
        lens: indexed.lens.clone(),
        captured_at: indexed.captured_at.clone(),
        exposure: indexed.exposure.clone(),
        aperture: indexed.aperture.clone(),
        iso: indexed.iso.clone(),
        focal_length: indexed.focal_length.clone(),
        exposure_compensation: indexed.exposure_compensation.clone(),
        dimensions: indexed.dimensions.clone(),
        shooting: indexed.shooting.clone(),
        orientation: indexed.orientation.clone(),
        decision,
        rating,
    }
}

fn emit_scan_update(
    app: &tauri::AppHandle,
    root: &str,
    phase: &str,
    processed: usize,
    total: usize,
) {
    let _ = app.emit(
        "cadris://scan-progress",
        ScanUpdate {
            root: root.into(),
            phase: phase.into(),
            processed,
            total,
        },
    );
}

pub fn migrate_renamed_decisions(
    connection: &Connection,
    indexed: &HashMap<String, IndexedPhoto>,
    current_paths: &HashSet<String>,
    fingerprints: &HashMap<String, String>,
    decisions: &HashMap<String, (String, u8)>,
) -> Result<(), String> {
    let mut missing_by_fingerprint = HashMap::<String, Vec<String>>::new();
    for (relative_path, photo) in indexed {
        if !current_paths.contains(relative_path) {
            if let Some(fingerprint) = photo.fingerprint.as_deref() {
                missing_by_fingerprint
                    .entry(fingerprint.into())
                    .or_default()
                    .push(relative_path.clone());
            }
        }
    }
    let mut new_by_fingerprint = HashMap::<String, Vec<String>>::new();
    for (relative_path, fingerprint) in fingerprints {
        if !indexed.contains_key(relative_path) {
            new_by_fingerprint
                .entry(fingerprint.clone())
                .or_default()
                .push(relative_path.clone());
        }
    }
    missing_by_fingerprint
        .values_mut()
        .for_each(|paths| paths.sort());
    new_by_fingerprint
        .values_mut()
        .for_each(|paths| paths.sort());
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| format!("無法開始決定遷移：{error}"))?;
    transaction
        .execute("DELETE FROM decision_migration_conflicts", [])
        .map_err(|error| format!("無法更新待處理的路徑變更：{error}"))?;
    for (fingerprint, old_paths) in missing_by_fingerprint {
        let Some(new_paths) = new_by_fingerprint.get(&fingerprint) else {
            continue;
        };
        if old_paths.len() == 1 && new_paths.len() == 1 {
            let migrated = transaction
                .execute(
                    "UPDATE decisions SET relative_path = ?1, updated_at = unixepoch()
                     WHERE relative_path = ?2
                       AND NOT EXISTS (SELECT 1 FROM decisions WHERE relative_path = ?1)",
                    params![new_paths[0], old_paths[0]],
                )
                .map_err(|error| format!("無法保留重新命名照片的決定：{error}"))?;
            if migrated > 0 {
                transaction
                    .execute(
                        "UPDATE native_sync_queue SET relative_path = ?1 WHERE relative_path = ?2",
                        params![new_paths[0], old_paths[0]],
                    )
                    .map_err(|error| format!("無法保留重新命名照片的同步項目：{error}"))?;
                continue;
            }
        }
        for old_path in old_paths {
            let Some((decision, rating)) = decisions.get(&old_path) else {
                continue;
            };
            if decision == "unreviewed" && *rating == 0 {
                continue;
            }
            let resolved = transaction
                .query_row(
                    "SELECT action FROM decision_migration_resolutions WHERE old_path = ?1 AND fingerprint = ?2",
                    params![old_path, fingerprint],
                    |row| row.get::<_, String>(0),
                )
                .ok();
            if resolved.is_some() {
                continue;
            }
            let candidate_paths_json = serde_json::to_string(new_paths)
                .map_err(|error| format!("無法儲存路徑變更候選：{error}"))?;
            transaction
                .execute(
                    "INSERT INTO decision_migration_conflicts(old_path, fingerprint, decision, rating, candidate_paths_json, detected_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, unixepoch())",
                    params![old_path, fingerprint, decision, rating, candidate_paths_json],
                )
                .map_err(|error| format!("無法記錄待處理的路徑變更：{error}"))?;
        }
    }
    transaction
        .commit()
        .map_err(|error| format!("無法完成決定遷移：{error}"))
}

fn spawn_background_thumbnail_warmup(
    root: PathBuf,
    relative_paths: Vec<String>,
    profile: &'static str,
    db: DbState,
) {
    let generation = WARMUP_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if relative_paths.is_empty() {
        return;
    }
    let _ = thread::Builder::new()
        .name("cadris-thumbnail-warmup".into())
        .spawn(move || {
            THUMBNAIL_POOL.install(|| {
                relative_paths.par_iter().for_each(|relative_path| {
                    if WARMUP_GENERATION.load(Ordering::Relaxed) != generation {
                        return;
                    }
                    let _ = build_thumbnail(
                        &root,
                        relative_path,
                        ThumbnailVariant::Grid,
                        profile,
                        false,
                        Some(&db),
                    );
                });
            });
        });
}

pub fn scan_library_worker(
    app: tauri::AppHandle,
    db: DbState,
    root: String,
    profile: &'static str,
) -> Result<Vec<Photo>, String> {
    let root = PathBuf::from(root);
    if !root.is_dir() {
        return Err("選取的位置不是資料夾".into());
    }
    // Cancel any running thumbnail warmup for an earlier library/scan.
    WARMUP_GENERATION.fetch_add(1, Ordering::SeqCst);

    let root_display = root.to_string_lossy().into_owned();
    emit_scan_update(&app, &root_display, "正在尋找照片", 0, 0);
    let files = collect_photos(&root)?;
    let candidates = files
        .into_iter()
        .filter_map(|(path, relative_path)| {
            let metadata = fs::metadata(&path).ok()?;
            Some(ScanCandidate {
                path,
                relative_path,
                size: metadata.len(),
                modified_at: modified_at(&metadata),
            })
        })
        .collect::<Vec<_>>();
    emit_scan_update(&app, &root_display, "讀取照片資訊", 0, candidates.len());

    let (indexed, saved_decisions) = db.with_manifest(&root, |connection, _| {
        Ok((
            read_indexed_photos(connection)?,
            read_decisions(connection)?,
        ))
    })?;

    let current_paths = candidates
        .iter()
        .map(|candidate| candidate.relative_path.clone())
        .collect::<HashSet<_>>();
    let refresh_paths = candidates
        .iter()
        .filter(|candidate| {
            indexed.get(&candidate.relative_path).is_none_or(|photo| {
                photo.size != candidate.size
                    || photo.modified_at != candidate.modified_at
                    || photo.fingerprint.is_none()
            })
        })
        .map(|candidate| candidate.relative_path.clone())
        .collect::<HashSet<_>>();

    let cached_count = candidates.len().saturating_sub(refresh_paths.len());
    emit_scan_update(
        &app,
        &root_display,
        "載入既有照片",
        cached_count,
        candidates.len(),
    );

    // Single-pass fingerprint + EXIF extraction for new/changed photos only.
    let completed = Arc::new(AtomicU64::new(cached_count as u64));
    let last_progress = Arc::new(AtomicU64::new(cached_count as u64));
    let changed_records = SCAN_POOL.install(|| {
        candidates
            .par_iter()
            .filter(|candidate| refresh_paths.contains(&candidate.relative_path))
            .map(|candidate| {
                let (fingerprint, exif) = read_changed_candidate(candidate);
                let processed = completed.fetch_add(1, Ordering::Relaxed) as usize + 1;
                if processed == candidates.len()
                    || processed.saturating_sub(last_progress.load(Ordering::Relaxed) as usize)
                        >= SCAN_PROGRESS_STEP
                {
                    let previous =
                        last_progress.fetch_max(processed as u64, Ordering::Relaxed) as usize;
                    if processed > previous
                        && (processed.saturating_sub(previous) >= SCAN_PROGRESS_STEP
                            || processed == candidates.len())
                    {
                        emit_scan_update(
                            &app,
                            &root_display,
                            "解析新增與變動照片",
                            processed,
                            candidates.len(),
                        );
                    }
                }
                (candidate, fingerprint, exif)
            })
            .collect::<Vec<_>>()
    });

    let mut fingerprints = HashMap::with_capacity(candidates.len());
    for candidate in &candidates {
        if !refresh_paths.contains(&candidate.relative_path) {
            if let Some(fingerprint) = indexed
                .get(&candidate.relative_path)
                .and_then(|photo| photo.fingerprint.clone())
            {
                fingerprints.insert(candidate.relative_path.clone(), fingerprint);
            }
        }
    }
    for (candidate, fingerprint, _) in &changed_records {
        fingerprints.insert(candidate.relative_path.clone(), fingerprint.clone());
    }

    let decisions = db.with_manifest(&root, |connection, _| {
        migrate_renamed_decisions(
            connection,
            &indexed,
            &current_paths,
            &fingerprints,
            &saved_decisions,
        )?;
        let _ = flush_native_sync_queue(&root, connection, 64);
        read_decisions(connection)
    })?;

    let mut photos = Vec::with_capacity(candidates.len());
    for candidate in &candidates {
        if !refresh_paths.contains(&candidate.relative_path) {
            if let Some(photo) = indexed.get(&candidate.relative_path) {
                photos.push(photo_from_index(&root, candidate, photo, &decisions));
            }
        }
    }
    for (candidate, _, exif) in changed_records {
        photos.push(photo_from_exif(candidate, exif, &decisions));
    }
    photos.sort_by_key(|photo| photo.name.to_lowercase());

    db.with_manifest(&root, |connection, _| {
        index_photos(connection, &photos, &fingerprints, &indexed)
    })?;

    emit_scan_update(&app, &root_display, "完成", photos.len(), photos.len());

    // Warm missing grid thumbnails lazily in the background without blocking library open.
    let warmup_paths = photos
        .iter()
        .map(|photo| photo.relative_path.clone())
        .collect::<Vec<_>>();
    spawn_background_thumbnail_warmup(root, warmup_paths, profile, db);

    Ok(photos)
}
