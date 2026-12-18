use crate::{
    core::{
        color::detect_color_space_from_head,
        db::{
            index_photos_with_digests, read_decision_extras, read_decisions, read_indexed_photos,
            DbState, DecisionMetadata,
        },
        geo::{parse_exif_gps, reverse_geocode_offline},
        makernotes::parse_makernotes,
        paths::{collect_photo_candidates, worker_count},
        sync::flush_native_sync_queue_detached,
        thumbnails::{
            build_thumbnail, foreground_thumbnails_active, has_cached_thumbnail,
            warmup_worker_count,
        },
    },
    models::{
        IndexedPhoto, Photo, PhotoExif, ScanCandidate, ScanUpdate, ThumbnailVariant,
        ThumbnailWarmupUpdate,
    },
};
use rayon::{prelude::*, ThreadPool, ThreadPoolBuilder};
use rusqlite::{params, Connection};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        LazyLock, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::Emitter;

static WARMUP_GENERATION: AtomicU64 = AtomicU64::new(0);

pub static SCAN_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(8))
        .thread_name(|index| format!("cadris-scan-{index}"))
        .build()
        .expect("建立 Cadris 掃描工作池失敗")
});

fn read_head_and_fingerprint(file: &mut fs::File, size: u64) -> Option<(Vec<u8>, String)> {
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
    Some((head, hasher.finalize().to_hex().to_string()))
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

fn extract_photo_exif(exif: exif::Exif) -> PhotoExif {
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
    let image_w = exif
        .get_field(exif::Tag::PixelXDimension, exif::In::PRIMARY)
        .or_else(|| exif.get_field(exif::Tag::ImageWidth, exif::In::PRIMARY))
        .and_then(|field| field.value.get_uint(0));
    let image_h = exif
        .get_field(exif::Tag::PixelYDimension, exif::In::PRIMARY)
        .or_else(|| exif.get_field(exif::Tag::ImageLength, exif::In::PRIMARY))
        .and_then(|field| field.value.get_uint(0));
    let image_dims = match (image_w, image_h) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h)),
        _ => None,
    };
    let orientation_num = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .and_then(|value| u16::try_from(value).ok())
        .unwrap_or(1);
    let make_raw = metadata_value(&exif, exif::Tag::Make);
    let maker_note_bytes = exif
        .get_field(exif::Tag::MakerNote, exif::In::PRIMARY)
        .and_then(|field| match &field.value {
            exif::Value::Undefined(bytes, _) | exif::Value::Byte(bytes) => Some(bytes.as_slice()),
            _ => None,
        });
    let subject_area_vals: Option<Vec<u32>> = exif
        .get_field(exif::Tag::SubjectArea, exif::In::PRIMARY)
        .and_then(|field| match &field.value {
            exif::Value::Short(vals) => Some(vals.iter().map(|&v| u32::from(v)).collect()),
            exif::Value::Long(vals) => Some(vals.clone()),
            _ => None,
        });
    let maker_info = parse_makernotes(
        make_raw.as_deref(),
        maker_note_bytes,
        subject_area_vals.as_deref(),
        image_dims,
        orientation_num,
    );
    let gps = parse_exif_gps(&exif);
    let gps_place = gps.map(|(lat, lon)| reverse_geocode_offline(lat, lon));
    PhotoExif {
        camera: join_metadata_values(vec![make_raw, metadata_value(&exif, exif::Tag::Model)], " "),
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
        color_space: None,
        af_points: maker_info.af_points,
        focus_mode: maker_info.focus_mode,
        shutter_count: maker_info.shutter_count,
        film_simulation: maker_info.film_simulation,
        gps_lat: gps.map(|(lat, _)| lat),
        gps_lon: gps.map(|(_, lon)| lon),
        gps_place,
    }
}

fn parse_exif_with_head(file: &mut fs::File, head: &[u8], file_size: u64) -> PhotoExif {
    // Bounded EXIF reader handles JPEG/HEIC/TIFF (<= 2 MiB) plus Fujifilm RAF and Canon CR3.
    let parsed_exif = crate::core::thumbnails::read_bounded_exif(file, head, file_size);
    let color_space = detect_color_space_from_head(head, parsed_exif.as_ref());
    let mut photo_exif = parsed_exif.map(extract_photo_exif).unwrap_or_default();
    photo_exif.color_space = color_space;
    photo_exif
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
    let Some((head, fingerprint)) = read_head_and_fingerprint(&mut file, candidate.size) else {
        return (fallback_fingerprint(candidate), PhotoExif::default());
    };
    let exif = parse_exif_with_head(&mut file, &head, candidate.size);
    (fingerprint, exif)
}

fn photo_from_exif(
    candidate: &ScanCandidate,
    exif: PhotoExif,
    decisions: &HashMap<String, (String, u8)>,
    extras: &HashMap<String, DecisionMetadata>,
) -> Photo {
    let (decision, rating) = decisions
        .get(&candidate.relative_path)
        .cloned()
        .unwrap_or_else(|| ("unreviewed".into(), 0));
    let meta = extras
        .get(&candidate.relative_path)
        .cloned()
        .unwrap_or_default();
    Photo {
        photo_id: String::new(),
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
        color_space: exif.color_space,
        af_points: exif.af_points,
        focus_mode: exif.focus_mode,
        shutter_count: exif.shutter_count,
        film_simulation: exif.film_simulation,
        gps_lat: exif.gps_lat,
        gps_lon: exif.gps_lon,
        gps_place: exif.gps_place,
        decision,
        rating,
        color_label: meta.color_label,
        note: meta.note,
        keywords: meta.keywords,
        iptc: meta.iptc,
    }
}

fn photo_from_index(
    root: &Path,
    candidate: &ScanCandidate,
    indexed: &IndexedPhoto,
    decisions: &HashMap<String, (String, u8)>,
    extras: &HashMap<String, DecisionMetadata>,
) -> Photo {
    let (decision, rating) = decisions
        .get(&candidate.relative_path)
        .cloned()
        .unwrap_or_else(|| ("unreviewed".into(), 0));
    let meta = extras
        .get(&candidate.relative_path)
        .cloned()
        .unwrap_or_default();
    Photo {
        photo_id: String::new(),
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
        color_space: indexed.color_space.clone(),
        af_points: indexed.af_points.clone(),
        focus_mode: indexed.focus_mode.clone(),
        shutter_count: indexed.shutter_count,
        film_simulation: indexed.film_simulation.clone(),
        gps_lat: indexed.gps_lat,
        gps_lon: indexed.gps_lon,
        gps_place: indexed.gps_place.clone(),
        decision,
        rating,
        color_label: meta.color_label,
        note: meta.note,
        keywords: meta.keywords,
        iptc: meta.iptc,
    }
}

fn emit_scan_update(
    app: &tauri::AppHandle,
    root: &str,
    phase: &str,
    processed: usize,
    total: usize,
    is_first_open: bool,
) {
    let _ = app.emit(
        "cadris://scan-progress",
        ScanUpdate {
            root: root.into(),
            phase: phase.into(),
            processed,
            total,
            is_first_open,
        },
    );
}

fn emit_warmup_update(
    app: &tauri::AppHandle,
    root: &str,
    processed: usize,
    total: usize,
    newly_generated: usize,
    done: bool,
) {
    let _ = app.emit(
        "cadris://thumbnail-progress",
        ThumbnailWarmupUpdate {
            root: root.into(),
            processed,
            total,
            newly_generated,
            done,
        },
    );
}

pub fn migrate_renamed_decisions(
    connection: &mut Connection,
    indexed: &HashMap<String, IndexedPhoto>,
    current_paths: &HashSet<String>,
    fingerprints: &HashMap<String, String>,
    decisions: &HashMap<String, (String, u8)>,
    digests: &HashMap<String, String>,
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
    // Preserve previously recorded unresolved conflicts whose old_path was removed from
    // `library_photos` on an earlier scan so subsequent scans never silently drop them.
    let existing_conflicts: Vec<(String, String, String, u8, Vec<String>)> = {
        let mut stmt = connection
            .prepare_cached(
                "SELECT old_path, fingerprint, decision, rating, candidate_paths_json
                 FROM decision_migration_conflicts",
            )
            .map_err(|error| format!("無法讀取待處理的路徑變更：{error}"))?;
        let rows = stmt
            .query_map([], |row| {
                let raw_candidates: String = row.get(4)?;
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, u8>(3)?,
                    serde_json::from_str::<Vec<String>>(&raw_candidates).unwrap_or_default(),
                ))
            })
            .map_err(|error| format!("無法讀取待處理的路徑變更：{error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("無法讀取待處理的路徑變更：{error}"))?
    };

    if missing_by_fingerprint.is_empty() && existing_conflicts.is_empty() {
        return Ok(());
    }

    // Only group fingerprints involved in a possible rename or a pending conflict.
    let mut current_by_fingerprint: HashMap<String, Vec<String>> = existing_conflicts
        .iter()
        .map(|(_, fingerprint, ..)| (fingerprint.clone(), Vec::new()))
        .collect();
    let mut counts = HashMap::<&str, usize>::new();
    for fingerprint in fingerprints.values() {
        *counts.entry(fingerprint).or_default() += 1;
    }
    let mut new_by_fingerprint = HashMap::<String, Vec<String>>::new();
    for (relative_path, fingerprint) in fingerprints {
        if missing_by_fingerprint.contains_key(fingerprint) && !indexed.contains_key(relative_path)
        {
            new_by_fingerprint
                .entry(fingerprint.clone())
                .or_default()
                .push(relative_path.clone());
        }
        if let Some(paths) = current_by_fingerprint.get_mut(fingerprint) {
            if current_paths.contains(relative_path) {
                paths.push(relative_path.clone());
            }
        }
    }
    for paths in missing_by_fingerprint
        .values_mut()
        .chain(new_by_fingerprint.values_mut())
    {
        paths.sort();
    }

    let transaction = connection
        .transaction()
        .map_err(|error| format!("無法開始決定遷移：{error}"))?;
    transaction
        .execute("DELETE FROM decision_migration_conflicts", [])
        .map_err(|error| format!("無法更新待處理的路徑變更：{error}"))?;

    let mut handled_old_paths = HashSet::<String>::new();
    for (fingerprint, old_paths) in missing_by_fingerprint {
        let Some(new_paths) = new_by_fingerprint.get(&fingerprint) else {
            continue;
        };
        let unique = old_paths.len() == 1
            && new_paths.len() == 1
            && counts.get(fingerprint.as_str()) == Some(&1)
            && super::portable::path_key(&old_paths[0]) != super::portable::path_key(&new_paths[0]);
        let verified = if let Some(hash) = digests.get(&new_paths[0]).filter(|_| unique) {
            transaction.query_row("SELECT EXISTS(SELECT 1 FROM portable_photos WHERE relative_path=?1 AND digest=?2)
            AND NOT EXISTS(SELECT 1 FROM portable_photos WHERE relative_path=?3)
            AND NOT EXISTS(SELECT 1 FROM decisions WHERE relative_path=?3)",
            params![old_paths[0],hash,new_paths[0]],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())?
        } else {
            false
        };
        if verified {
            super::portable::move_identity(&transaction, &old_paths[0], &new_paths[0])?;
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
                        "INSERT INTO native_sync_queue(relative_path, decision, color_label, queued_at, attempts, last_error)
                         SELECT ?1, decision, color_label, queued_at, attempts, last_error
                         FROM native_sync_queue WHERE relative_path = ?2
                         ON CONFLICT(relative_path) DO UPDATE SET
                            decision = excluded.decision, color_label = excluded.color_label,
                            queued_at = excluded.queued_at, attempts = 0, last_error = NULL",
                        params![new_paths[0], old_paths[0]],
                    )
                    .map_err(|error| format!("無法保留重新命名照片的同步項目：{error}"))?;
                transaction
                    .execute(
                        "DELETE FROM native_sync_queue WHERE relative_path = ?1",
                        params![old_paths[0]],
                    )
                    .map_err(|error| format!("無法清理舊路徑同步項目：{error}"))?;
                handled_old_paths.insert(old_paths[0].clone());
                continue;
            }
        }
        for old_path in old_paths {
            let Some((decision, rating)) = decisions.get(&old_path) else {
                continue;
            };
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
            handled_old_paths.insert(old_path);
        }
    }

    for (old_path, fingerprint, saved_decision, saved_rating, prev_candidates) in existing_conflicts
    {
        if handled_old_paths.contains(&old_path) || current_paths.contains(&old_path) {
            continue;
        }
        let Some((decision, rating)) = decisions.get(&old_path) else {
            continue;
        };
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
        let mut live_candidates: Vec<String> = prev_candidates
            .into_iter()
            .filter(|candidate| current_paths.contains(candidate))
            .collect();
        if let Some(matched) = current_by_fingerprint.get(&fingerprint) {
            live_candidates.extend(matched.iter().cloned());
        }
        live_candidates.sort();
        live_candidates.dedup();
        if live_candidates.is_empty() {
            continue;
        }
        let candidate_paths_json = serde_json::to_string(&live_candidates)
            .map_err(|error| format!("無法儲存路徑變更候選：{error}"))?;
        let final_decision = if decision.is_empty() {
            saved_decision.as_str()
        } else {
            decision.as_str()
        };
        let final_rating = if *rating == 0 && saved_rating > 0 {
            saved_rating
        } else {
            *rating
        };
        transaction
            .execute(
                "INSERT INTO decision_migration_conflicts(old_path, fingerprint, decision, rating, candidate_paths_json, detected_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, unixepoch())",
                params![old_path, fingerprint, final_decision, final_rating, candidate_paths_json],
            )
            .map_err(|error| format!("無法保留待處理的路徑變更：{error}"))?;
    }

    transaction
        .commit()
        .map_err(|error| format!("無法完成決定遷移：{error}"))
}

pub fn stop_warmup() {
    WARMUP_GENERATION.fetch_add(1, Ordering::SeqCst);
}

fn wait_for_foreground_idle(generation: u64) -> bool {
    while foreground_thumbnails_active() {
        if WARMUP_GENERATION.load(Ordering::Relaxed) != generation {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    WARMUP_GENERATION.load(Ordering::Relaxed) == generation
}

fn spawn_background_thumbnail_warmup(
    app: tauri::AppHandle,
    root: PathBuf,
    root_display: String,
    items: Vec<(String, u64, u64)>,
    profile: &'static str,
    db: DbState,
) {
    let generation = WARMUP_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let total = items.len();
    if total == 0 {
        emit_warmup_update(&app, &root_display, 0, 0, 0, true);
        return;
    }

    let _ = thread::Builder::new()
        .name("cadris-thumbnail-warmup".into())
        .spawn(move || {
            let mut missing = Vec::new();
            for (relative_path, size, modified_at) in items {
                if WARMUP_GENERATION.load(Ordering::Relaxed) != generation {
                    return;
                }
                if !has_cached_thumbnail(
                    &root,
                    &relative_path,
                    size,
                    modified_at,
                    ThumbnailVariant::Grid,
                    profile,
                ) {
                    missing.push(relative_path);
                }
            }

            let already_cached = total.saturating_sub(missing.len());
            if missing.is_empty() {
                emit_warmup_update(&app, &root_display, total, total, 0, true);
                return;
            }

            emit_warmup_update(&app, &root_display, already_cached, total, 0, false);

            let cursor = AtomicUsize::new(0);
            let completed = AtomicUsize::new(already_cached);
            let generated = AtomicUsize::new(0);
            let last_emitted = Mutex::new(Instant::now());
            let worker_total = warmup_worker_count().max(1);

            // Use dedicated OS threads rather than a Rayon pool so `rawler` / `jxl-oxide`
            // internal parallelism cannot work-steal another thumbnail job onto the same thread.
            thread::scope(|scope| {
                for worker_index in 0..worker_total {
                    let app = &app;
                    let root = &root;
                    let root_display = &root_display;
                    let missing = &missing;
                    let db = &db;
                    let cursor = &cursor;
                    let completed = &completed;
                    let generated = &generated;
                    let last_emitted = &last_emitted;
                    let _ = thread::Builder::new()
                        .name(format!("cadris-warmup-{worker_index}"))
                        .spawn_scoped(scope, move || loop {
                            if !wait_for_foreground_idle(generation) {
                                break;
                            }
                            let index = cursor.fetch_add(1, Ordering::Relaxed);
                            let Some(relative_path) = missing.get(index) else {
                                break;
                            };
                            if let Ok(Some(_)) = build_thumbnail(
                                root,
                                relative_path,
                                ThumbnailVariant::Grid,
                                profile,
                                false,
                                Some(db),
                            ) {
                                generated.fetch_add(1, Ordering::Relaxed);
                            }
                            let done_count = completed.fetch_add(1, Ordering::Relaxed) + 1;
                            let should_emit = done_count >= total
                                || last_emitted
                                    .try_lock()
                                    .map(|mut timestamp| {
                                        if timestamp.elapsed() >= Duration::from_millis(120) {
                                            *timestamp = Instant::now();
                                            true
                                        } else {
                                            false
                                        }
                                    })
                                    .unwrap_or(false);
                            if should_emit
                                && WARMUP_GENERATION.load(Ordering::Relaxed) == generation
                            {
                                emit_warmup_update(
                                    app,
                                    root_display,
                                    done_count.min(total),
                                    total,
                                    generated.load(Ordering::Relaxed),
                                    false,
                                );
                            }
                        });
                }
            });

            if WARMUP_GENERATION.load(Ordering::Relaxed) == generation {
                emit_warmup_update(
                    &app,
                    &root_display,
                    total,
                    total,
                    generated.load(Ordering::Relaxed),
                    true,
                );
            }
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
    emit_scan_update(&app, &root_display, "正在尋找照片", 0, 0, false);
    let candidates = collect_photo_candidates(&root, |found| {
        emit_scan_update(&app, &root_display, "正在尋找照片", found, 0, false);
    })?;

    let mut names = HashSet::new();
    for item in &candidates {
        if !names.insert(super::portable::path_key(&item.relative_path)) {
            return Err(format!(
                "有檔名僅大小寫或 Unicode 寫法不同，請確認並分別重新命名：{}",
                item.relative_path
            ));
        }
    }
    let (indexed, saved_decisions, missing_digest) = db.with_manifest(&root, |connection, _| {
        Ok((
            read_indexed_photos(connection)?,
            read_decisions(connection)?,
            {
                let mut q = connection
                    .prepare("SELECT relative_path FROM portable_photos WHERE digest IS NULL")
                    .map_err(|e| e.to_string())?;
                let missing = q
                    .query_map([], |r| r.get::<_, String>(0))
                    .map_err(|e| e.to_string())?
                    .collect::<Result<HashSet<_>, _>>()
                    .map_err(|e| e.to_string())?;
                missing
            },
        ))
    })?;
    let is_first_open = indexed.is_empty() && !candidates.is_empty();
    emit_scan_update(
        &app,
        &root_display,
        if is_first_open {
            "首次建立照片索引"
        } else {
            "讀取照片資訊"
        },
        0,
        candidates.len(),
        is_first_open,
    );

    let current_paths = candidates
        .iter()
        .map(|candidate| candidate.relative_path.clone())
        .collect::<HashSet<_>>();
    let refresh_paths = candidates
        .iter()
        .filter(|candidate| {
            indexed.get(&candidate.relative_path).is_none_or(|photo| {
                missing_digest.contains(&candidate.relative_path)
                    || photo.size != candidate.size
                    || photo.modified_at != candidate.modified_at
                    || photo.fingerprint.is_none()
            })
        })
        .map(|candidate| candidate.relative_path.clone())
        .collect::<HashSet<_>>();

    // A portable drive can return with a replacement at a previously reviewed path.
    if db.first_scan {
        let checked = saved_decisions
            .keys()
            .filter(|p| current_paths.contains(*p) && !refresh_paths.contains(*p));
        super::portable::verify_sources(&db, &root, checked)?;
    }
    let cached_count = candidates.len().saturating_sub(refresh_paths.len());
    if cached_count > 0 {
        emit_scan_update(
            &app,
            &root_display,
            "載入既有照片",
            cached_count,
            candidates.len(),
            is_first_open,
        );
    }

    // Reuse indexed metadata and hashes for unchanged paths across mount points.
    let progress_step = (refresh_paths.len() / 40).clamp(1, 16);
    let extract_phase = if is_first_open {
        "首次建立照片索引"
    } else {
        "解析新增與變動照片"
    };
    let completed = AtomicU64::new(cached_count as u64);
    let last_progress = AtomicU64::new(cached_count as u64);
    let changed_records = SCAN_POOL.install(|| {
        candidates
            .par_iter()
            .filter(|candidate| refresh_paths.contains(&candidate.relative_path))
            .map(|candidate| {
                let (fingerprint, exif) = read_changed_candidate(candidate);
                let digest = crate::core::paths::file_blake3_hex(&candidate.path)?;
                let metadata = candidate
                    .path
                    .symlink_metadata()
                    .map_err(|e| e.to_string())?;
                if !metadata.file_type().is_file()
                    || metadata.len() != candidate.size
                    || crate::core::paths::modified_at(&metadata) != candidate.modified_at
                {
                    return Err(format!(
                        "掃描時檔案已改變，請重新整理：{}",
                        candidate.relative_path
                    ));
                }
                let processed = completed.fetch_add(1, Ordering::Relaxed) as usize + 1;
                if processed == candidates.len()
                    || processed.saturating_sub(last_progress.load(Ordering::Relaxed) as usize)
                        >= progress_step
                {
                    let previous =
                        last_progress.fetch_max(processed as u64, Ordering::Relaxed) as usize;
                    if processed > previous
                        && (processed.saturating_sub(previous) >= progress_step
                            || processed == candidates.len())
                    {
                        emit_scan_update(
                            &app,
                            &root_display,
                            extract_phase,
                            processed,
                            candidates.len(),
                            is_first_open,
                        );
                    }
                }
                Ok((candidate, fingerprint, exif, digest))
            })
            .collect::<Result<Vec<_>, String>>()
    })?;

    let mut digests = HashMap::new();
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
    for (candidate, fingerprint, _, digest) in &changed_records {
        digests.insert(candidate.relative_path.clone(), digest.clone());
        fingerprints.insert(candidate.relative_path.clone(), fingerprint.clone());
    }

    let (decisions, extras) = db.with_manifest(&root, |connection, _| {
        super::portable::validate_changed(connection, &digests)?;
        migrate_renamed_decisions(
            connection,
            &indexed,
            &current_paths,
            &fingerprints,
            &saved_decisions,
            &digests,
        )?;
        Ok((
            read_decisions(connection)?,
            read_decision_extras(connection)?,
        ))
    })?;
    let _ = flush_native_sync_queue_detached(&db, &root, 64, false);

    let mut photos = Vec::with_capacity(candidates.len());
    for candidate in &candidates {
        if !refresh_paths.contains(&candidate.relative_path) {
            if let Some(photo) = indexed.get(&candidate.relative_path) {
                photos.push(photo_from_index(
                    &root, candidate, photo, &decisions, &extras,
                ));
            }
        }
    }
    for (candidate, _, exif, _) in changed_records {
        photos.push(photo_from_exif(candidate, exif, &decisions, &extras));
    }
    photos.sort_by_cached_key(|photo| photo.name.to_lowercase());

    if !refresh_paths.is_empty() || indexed.len() != photos.len() {
        emit_scan_update(
            &app,
            &root_display,
            "儲存圖庫索引",
            photos.len(),
            photos.len(),
            is_first_open,
        );
    }

    let mut ids = db.with_manifest(&root, |connection, _| {
        index_photos_with_digests(connection, &photos, &fingerprints, &indexed, &digests)?;
        super::portable::photo_ids(connection)
    })?;
    for photo in &mut photos {
        photo.photo_id = ids
            .remove(&photo.relative_path)
            .ok_or("照片識別資料不完整")?;
    }

    emit_scan_update(
        &app,
        &root_display,
        "完成",
        photos.len(),
        photos.len(),
        is_first_open,
    );

    // Warm missing grid thumbnails in library order on a dedicated low-priority pool.
    let warmup_items = photos
        .iter()
        .filter(|photo| !crate::core::paths::is_video_extension(&photo.extension))
        .map(|photo| (photo.relative_path.clone(), photo.size, photo.modified_at))
        .collect::<Vec<_>>();
    spawn_background_thumbnail_warmup(app, root, root_display, warmup_items, profile, db);

    Ok(photos)
}
