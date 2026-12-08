use crate::{
    core::{
        paths::{library_photo_path, validate_relative_path},
        sync::read_native_finder_tags,
    },
    models::{ExportRequest, ImportDecisionsResult, XmpSyncResult},
};
use rusqlite::{params, Connection};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub struct ExportRow {
    pub relative_path: String,
    pub name: String,
    pub extension: String,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub captured_at: Option<String>,
    pub decision: String,
    pub rating: u8,
    pub color_label: String,
    pub note: String,
}

fn decision_priority(decision: &str) -> u8 {
    match decision {
        "keep" => 2,
        "reject" => 1,
        _ => 0,
    }
}

fn csv_cell(value: &str) -> String {
    let neutralized = if value
        .chars()
        .next()
        .is_some_and(|first| matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r'))
    {
        format!("'{value}")
    } else {
        value.to_string()
    };
    format!("\"{}\"", neutralized.replace('"', "\"\""))
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn xmp_label_for(decision: &str, color_label: &str) -> &'static str {
    match color_label {
        "red" => "Red",
        "yellow" => "Yellow",
        "blue" => "Blue",
        "purple" => "Purple",
        _ => match decision {
            "keep" => "Cadris Keep",
            "reject" => "Cadris Reject",
            _ => "",
        },
    }
}

/// Safely creates or merges `xmp:Rating`, `xmp:Label`, and `dc:description` inside an XMP sidecar
/// while preserving all existing Adobe Camera Raw / Lightroom / Capture One / IPTC tags.
pub fn merge_xmp_content(
    existing: Option<&str>,
    decision: &str,
    rating: u8,
    color_label: &str,
    note: &str,
) -> String {
    let label = xmp_label_for(decision, color_label);
    let trimmed_note = note.trim();
    let Some(raw) = existing.filter(|text| text.contains("<rdf:Description")) else {
        let desc_block = if trimmed_note.is_empty() {
            String::new()
        } else {
            format!(
                "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>",
                xml_escape(trimmed_note)
            )
        };
        return if desc_block.is_empty() {
            format!(
                "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmp:Rating=\"{rating}\" xmp:Label=\"{label}\" /></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
            )
        } else {
            format!(
                "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmp:Rating=\"{rating}\" xmp:Label=\"{label}\">{desc_block}</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
            )
        };
    };

    let mut content = raw.to_string();
    let Some(desc_start) = content.find("<rdf:Description") else {
        return merge_xmp_content(None, decision, rating, color_label, note);
    };
    let Some(rel_end) = content[desc_start..].find('>') else {
        return merge_xmp_content(None, decision, rating, color_label, note);
    };
    let tag_end = desc_start + rel_end;
    let self_closing = content[desc_start..tag_end].trim_end().ends_with('/');
    let open_end = if self_closing {
        content[desc_start..tag_end]
            .rfind('/')
            .map(|idx| desc_start + idx)
            .unwrap_or(tag_end)
    } else {
        tag_end
    };

    let mut open_tag = content[desc_start..open_end].to_string();
    if !open_tag.contains("xmlns:xmp=") {
        open_tag.push_str(" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"");
    }
    if !trimmed_note.is_empty() && !open_tag.contains("xmlns:dc=") && !content.contains("xmlns:dc=")
    {
        open_tag.push_str(" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"");
    }
    open_tag = upsert_xml_attribute(&open_tag, "xmp:Rating", &rating.to_string());
    open_tag = upsert_xml_attribute(&open_tag, "xmp:Label", label);

    if self_closing {
        if trimmed_note.is_empty() {
            content.replace_range(desc_start..=tag_end, &format!("{open_tag} />"));
        } else {
            let desc_block = format!(
                "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>",
                xml_escape(trimmed_note)
            );
            content.replace_range(
                desc_start..=tag_end,
                &format!("{open_tag}>{desc_block}</rdf:Description>"),
            );
        }
    } else {
        content.replace_range(desc_start..tag_end, &open_tag);
        if !trimmed_note.is_empty() {
            let desc_block = format!(
                "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>",
                xml_escape(trimmed_note)
            );
            if let (Some(ds), Some(de)) = (
                content.find("<dc:description"),
                content.find("</dc:description>"),
            ) {
                if de > ds {
                    content.replace_range(ds..de + "</dc:description>".len(), &desc_block);
                }
            } else if let Some(close_desc) = content.find("</rdf:Description>") {
                content.insert_str(close_desc, &desc_block);
            }
        }
    }

    content
}

fn upsert_xml_attribute(tag: &str, name: &str, value: &str) -> String {
    let pattern = format!("{name}=\"");
    if let Some(start) = tag.find(&pattern) {
        let val_start = start + pattern.len();
        if let Some(rel_end) = tag[val_start..].find('"') {
            let mut updated = tag.to_string();
            updated.replace_range(val_start..val_start + rel_end, &xml_escape(value));
            return updated;
        }
    }
    format!("{tag} {name}=\"{}\"", xml_escape(value))
}

fn extract_xml_attribute(content: &str, name: &str) -> Option<String> {
    let pattern = format!("{name}=\"");
    let start = content.find(&pattern)? + pattern.len();
    let end = start + content[start..].find('"')?;
    Some(xml_unescape(&content[start..end]))
}

pub fn parse_xmp_metadata(
    content: &str,
) -> (Option<String>, Option<u8>, Option<String>, Option<String>) {
    let rating = extract_xml_attribute(content, "xmp:Rating")
        .and_then(|value| value.trim().parse::<u8>().ok())
        .map(|value| value.min(5));
    let label_raw = extract_xml_attribute(content, "xmp:Label").unwrap_or_default();
    let label_lower = label_raw.trim().to_ascii_lowercase();
    let decision = match label_lower.as_str() {
        "cadris keep" | "keep" | "pick" | "select" => Some("keep".to_string()),
        "cadris reject" | "reject" => Some("reject".to_string()),
        _ => None,
    };
    let color_label = match label_lower.as_str() {
        "red" | "紅" => Some("red".to_string()),
        "yellow" | "黃" => Some("yellow".to_string()),
        "blue" | "藍" => Some("blue".to_string()),
        "purple" | "紫" => Some("purple".to_string()),
        _ => None,
    };
    let note = content.find("<dc:description").and_then(|start| {
        let tail = &content[start..];
        let li_start = tail.find("<rdf:li")?;
        let gt = tail[li_start..].find('>')? + li_start + 1;
        let li_end = tail[gt..].find("</rdf:li>")? + gt;
        let text = xml_unescape(tail[gt..li_end].trim());
        (!text.is_empty()).then_some(text)
    });
    (decision, rating, color_label, note)
}

pub fn read_export_rows(connection: &Connection) -> Result<Vec<ExportRow>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT p.relative_path, p.name, p.extension, p.camera, p.lens, p.captured_at, d.decision, d.rating, d.color_label, d.note
             FROM library_photos p LEFT JOIN decisions d ON d.relative_path = p.relative_path ORDER BY p.relative_path",
        )
        .map_err(|error| format!("無法準備匯出：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok(ExportRow {
                relative_path: row.get::<_, String>(0)?,
                name: row.get::<_, String>(1)?,
                extension: row.get::<_, String>(2)?,
                camera: row.get::<_, Option<String>>(3)?,
                lens: row.get::<_, Option<String>>(4)?,
                captured_at: row.get::<_, Option<String>>(5)?,
                decision: row
                    .get::<_, Option<String>>(6)?
                    .unwrap_or_else(|| "unreviewed".into()),
                rating: row.get::<_, Option<u8>>(7)?.unwrap_or(0),
                color_label: row
                    .get::<_, Option<String>>(8)?
                    .unwrap_or_else(|| "none".into()),
                note: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
            })
        })
        .map_err(|error| format!("無法讀取匯出資料：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取匯出資料：{error}"))?;
    Ok(rows)
}

pub fn write_export_rows(rows: Vec<ExportRow>, request: ExportRequest) -> Result<(), String> {
    let destination = PathBuf::from(request.destination);
    match request.format.as_str() {
        "csv" => {
            let mut content = String::from(
                "relative_path,name,extension,camera,lens,captured_at,decision,rating,color_label,note\n",
            );
            for row in rows {
                content.push_str(
                    &[
                        row.relative_path,
                        row.name,
                        row.extension,
                        row.camera.unwrap_or_default(),
                        row.lens.unwrap_or_default(),
                        row.captured_at.unwrap_or_default(),
                        row.decision,
                        row.rating.to_string(),
                        row.color_label,
                        row.note,
                    ]
                    .iter()
                    .map(|value| csv_cell(value))
                    .collect::<Vec<_>>()
                    .join(","),
                );
                content.push('\n');
            }
            fs::write(&destination, content).map_err(|error| format!("無法寫入 CSV：{error}"))?;
        }
        "json" => {
            let data = rows
                .into_iter()
                .map(|row| {
                    serde_json::json!({
                        "relativePath": row.relative_path,
                        "name": row.name,
                        "extension": row.extension,
                        "camera": row.camera,
                        "lens": row.lens,
                        "capturedAt": row.captured_at,
                        "decision": row.decision,
                        "rating": row.rating,
                        "colorLabel": row.color_label,
                        "note": row.note
                    })
                })
                .collect::<Vec<_>>();
            fs::write(
                &destination,
                serde_json::to_string_pretty(&serde_json::json!({"schema": 2, "decisions": data}))
                    .map_err(|error| error.to_string())?,
            )
            .map_err(|error| format!("無法寫入 JSON：{error}"))?;
        }
        "xmp" => {
            let destination = destination.join("Cadris XMP");
            if destination.exists() {
                return Err("選取的位置已有 Cadris XMP 輸出資料夾，請選擇另一個位置".into());
            }
            let mut sidecars = BTreeMap::<PathBuf, (String, u8, String, String)>::new();
            for row in rows {
                let relative = validate_relative_path(&row.relative_path)
                    .map_err(|_| format!("拒絕匯出不安全的相對路徑：{}", row.relative_path))?;
                let sidecar = destination.join(relative).with_extension("xmp");
                if !sidecar.starts_with(&destination) {
                    return Err(format!(
                        "拒絕匯出超出目標資料夾的路徑：{}",
                        row.relative_path
                    ));
                }
                let replace = sidecars.get(&sidecar).is_none_or(
                    |(existing_decision, existing_rating, _, _)| {
                        (decision_priority(&row.decision), row.rating)
                            > (decision_priority(existing_decision), *existing_rating)
                    },
                );
                if replace {
                    sidecars.insert(
                        sidecar,
                        (row.decision, row.rating, row.color_label, row.note),
                    );
                }
            }
            fs::create_dir_all(&destination)
                .map_err(|error| format!("無法建立 XMP 輸出資料夾：{error}"))?;
            for (sidecar, (decision, rating, color_label, note)) in sidecars {
                if let Some(parent) = sidecar.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("無法建立 XMP 子資料夾：{error}"))?;
                }
                let xmp = merge_xmp_content(None, &decision, rating, &color_label, &note);
                fs::write(sidecar, xmp).map_err(|error| format!("無法寫入 XMP：{error}"))?;
            }
        }
        _ => return Err("不支援的匯出格式".into()),
    }
    Ok(())
}

/// Safely writes or merges sibling `<stem>.xmp` sidecar files directly inside the photo library.
/// Never touches original RAW/JPEG bytes; writes atomically via `.xmp.tmp` + rename.
pub fn sync_inplace_xmp_sidecars(
    root: &Path,
    rows: Vec<ExportRow>,
    only_paths: Option<&HashSet<String>>,
) -> Result<XmpSyncResult, String> {
    let mut sidecars = BTreeMap::<PathBuf, (String, u8, String, String)>::new();
    let mut skipped = 0_usize;

    for row in rows {
        if let Some(filter) = only_paths {
            if !filter.contains(&row.relative_path) {
                continue;
            }
        }
        let has_metadata = row.decision != "unreviewed"
            || row.rating > 0
            || row.color_label != "none"
            || !row.note.trim().is_empty();
        if !has_metadata && only_paths.is_none() {
            skipped += 1;
            continue;
        }
        let relative = validate_relative_path(&row.relative_path)
            .map_err(|_| format!("拒絕同步不安全的相對路徑：{}", row.relative_path))?;
        let sidecar = root.join(relative).with_extension("xmp");
        if !sidecar.starts_with(root) {
            return Err(format!("拒絕同步超出圖庫的路徑：{}", row.relative_path));
        }
        let replace =
            sidecars
                .get(&sidecar)
                .is_none_or(|(existing_decision, existing_rating, _, _)| {
                    (decision_priority(&row.decision), row.rating)
                        > (decision_priority(existing_decision), *existing_rating)
                });
        if replace {
            sidecars.insert(
                sidecar,
                (row.decision, row.rating, row.color_label, row.note),
            );
        }
    }

    let mut written = 0_usize;
    let mut failed = Vec::new();
    for (sidecar, (decision, rating, color_label, note)) in sidecars {
        let write_attempt: Result<(), String> = (|| {
            let existing = if sidecar.is_file() {
                fs::read_to_string(&sidecar).ok()
            } else {
                None
            };
            let merged =
                merge_xmp_content(existing.as_deref(), &decision, rating, &color_label, &note);
            let temp = sidecar.with_extension("xmp.tmp");
            fs::write(&temp, merged).map_err(|error| format!("寫入暫存 XMP 失敗：{error}"))?;
            fs::rename(&temp, &sidecar).map_err(|error| {
                let _ = fs::remove_file(&temp);
                format!("更新 XMP 失敗：{error}")
            })?;
            Ok(())
        })();
        match write_attempt {
            Ok(()) => written += 1,
            Err(error) => failed.push(format!("{}: {error}", sidecar.display())),
        }
    }

    Ok(XmpSyncResult {
        written,
        skipped,
        failed,
    })
}

pub fn import_external_decisions_impl(
    connection: &mut Connection,
    root: &Path,
    source: &str,
    json_path: Option<&Path>,
    only_unreviewed: bool,
) -> Result<ImportDecisionsResult, String> {
    let rows = read_export_rows(connection)?;
    let mut updates: Vec<(String, String, u8, String, String)> = Vec::new();
    let mut skipped = 0_usize;

    match source {
        "xmp" => {
            for row in rows {
                if only_unreviewed
                    && (row.decision != "unreviewed"
                        || row.rating > 0
                        || row.color_label != "none"
                        || !row.note.is_empty())
                {
                    skipped += 1;
                    continue;
                }
                let Ok(photo_path) = library_photo_path(root, &row.relative_path) else {
                    continue;
                };
                let sidecar = photo_path.with_extension("xmp");
                let Ok(content) = fs::read_to_string(&sidecar) else {
                    continue;
                };
                let (decision, rating, color_label, note) = parse_xmp_metadata(&content);
                if decision.is_none() && rating.is_none() && color_label.is_none() && note.is_none()
                {
                    continue;
                }
                updates.push((
                    row.relative_path,
                    decision.unwrap_or(row.decision),
                    rating.unwrap_or(row.rating),
                    color_label.unwrap_or(row.color_label),
                    note.unwrap_or(row.note),
                ));
            }
        }
        "finder" => {
            for row in rows {
                if only_unreviewed && (row.decision != "unreviewed" || row.color_label != "none") {
                    skipped += 1;
                    continue;
                }
                let Ok(photo_path) = library_photo_path(root, &row.relative_path) else {
                    continue;
                };
                let tags = read_native_finder_tags(&photo_path);
                if tags.is_empty() {
                    continue;
                }
                let mut next_decision = row.decision.clone();
                let mut next_color = row.color_label.clone();
                for tag in tags {
                    let name = tag.split('\n').next().unwrap_or(&tag);
                    match name {
                        "Cadris: Keep" => next_decision = "keep".into(),
                        "Cadris: Reject" => next_decision = "reject".into(),
                        "Cadris: Red" | "Red" | "紅色" => next_color = "red".into(),
                        "Cadris: Yellow" | "Yellow" | "黃色" => next_color = "yellow".into(),
                        "Cadris: Blue" | "Blue" | "藍色" => next_color = "blue".into(),
                        "Cadris: Purple" | "Purple" | "紫色" => next_color = "purple".into(),
                        _ => {}
                    }
                }
                if next_decision != row.decision || next_color != row.color_label {
                    updates.push((
                        row.relative_path,
                        next_decision,
                        row.rating,
                        next_color,
                        row.note,
                    ));
                }
            }
        }
        "json" => {
            let path = json_path.ok_or_else(|| "請選擇要匯入的 Cadris JSON 檔案".to_string())?;
            let raw =
                fs::read_to_string(path).map_err(|error| format!("無法讀取 JSON 檔案：{error}"))?;
            let parsed: serde_json::Value =
                serde_json::from_str(&raw).map_err(|error| format!("JSON 格式無效：{error}"))?;
            let entries = parsed
                .get("decisions")
                .and_then(|value| value.as_array())
                .ok_or_else(|| "JSON 缺少 decisions 清單".to_string())?;
            let existing_map = rows
                .into_iter()
                .map(|row| (row.relative_path.clone(), row))
                .collect::<BTreeMap<_, _>>();
            for entry in entries {
                let Some(rel) = entry.get("relativePath").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(existing) = existing_map.get(rel) else {
                    continue;
                };
                if only_unreviewed
                    && (existing.decision != "unreviewed"
                        || existing.rating > 0
                        || existing.color_label != "none"
                        || !existing.note.is_empty())
                {
                    skipped += 1;
                    continue;
                }
                let decision = entry
                    .get("decision")
                    .and_then(|v| v.as_str())
                    .filter(|v| matches!(*v, "unreviewed" | "keep" | "reject"))
                    .unwrap_or(&existing.decision)
                    .to_string();
                let rating = entry
                    .get("rating")
                    .and_then(|v| v.as_u64())
                    .map(|v| v.min(5) as u8)
                    .unwrap_or(existing.rating);
                let color_label = entry
                    .get("colorLabel")
                    .and_then(|v| v.as_str())
                    .filter(|v| matches!(*v, "none" | "red" | "yellow" | "blue" | "purple"))
                    .unwrap_or(&existing.color_label)
                    .to_string();
                let note = entry
                    .get("note")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&existing.note)
                    .to_string();
                updates.push((rel.to_string(), decision, rating, color_label, note));
            }
        }
        _ => return Err("不支援的匯入來源".into()),
    }

    let imported = updates.len();
    if imported > 0 {
        let transaction = connection
            .transaction()
            .map_err(|error| format!("無法寫入匯入的決定：{error}"))?;
        {
            let mut stmt = transaction
                .prepare_cached(
                    "INSERT INTO decisions(relative_path, decision, rating, color_label, note, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET
                        decision = excluded.decision,
                        rating = excluded.rating,
                        color_label = excluded.color_label,
                        note = excluded.note,
                        updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備匯入寫入：{error}"))?;
            for (rel, decision, rating, color_label, note) in updates {
                stmt.execute(params![rel, decision, rating, color_label, note])
                    .map_err(|error| format!("無法套用匯入決定：{error}"))?;
            }
        }
        transaction
            .commit()
            .map_err(|error| format!("無法完成匯入決定：{error}"))?;
    }

    Ok(ImportDecisionsResult { imported, skipped })
}

#[cfg(test)]
pub fn export_library_decisions(
    connection: &Connection,
    request: ExportRequest,
) -> Result<(), String> {
    let rows = read_export_rows(connection)?;
    write_export_rows(rows, request)
}
