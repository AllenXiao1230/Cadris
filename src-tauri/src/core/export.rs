use crate::{
    core::{
        paths::{library_photo_path, validate_relative_path},
        sync::read_native_finder_tags,
    },
    models::{ExportRequest, ImportDecisionsResult, XmpSyncResult},
};
use quick_xml::{
    events::{BytesEnd, BytesStart, BytesText, Event},
    Reader, Writer, XmlVersion,
};
use rusqlite::{params, Connection};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

const MAX_XMP_READ_BYTES: u64 = 2 * 1024 * 1024;
const MAX_JSON_IMPORT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_NOTE_CHARS: usize = 8_192;

fn read_bounded_regular_file(path: &Path, max_bytes: u64) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|error| format!("無法讀取檔案資訊：{error}"))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("拒絕讀取符號連結或非一般檔案".into());
    }
    if meta.len() > max_bytes {
        return Err("檔案過大，超出安全讀取上限".into());
    }
    let file = fs::File::open(path).map_err(|error| format!("無法開啟檔案：{error}"))?;
    let mut buffer = String::new();
    let mut limited = file.take(max_bytes.saturating_add(1));
    limited
        .read_to_string(&mut buffer)
        .map_err(|error| format!("無法讀取檔案內容：{error}"))?;
    if buffer.len() as u64 > max_bytes {
        return Err("檔案過大，超出安全讀取上限".into());
    }
    Ok(buffer)
}

fn verify_safe_target_file(path: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err("拒絕覆寫符號連結或非一般檔案".into());
        }
    }
    Ok(())
}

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

pub(crate) fn csv_cell(value: &str) -> String {
    let first_raw = value.chars().next();
    let first_trimmed = value.trim_start().chars().next();
    let is_formula_trigger = |ch: char| matches!(ch, '=' | '+' | '-' | '@' | '\t' | '\r' | '\n');
    let neutralized = if first_raw.is_some_and(is_formula_trigger)
        || first_trimmed.is_some_and(is_formula_trigger)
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

fn build_fresh_xmp(decision: &str, rating: u8, color_label: &str, note: &str) -> String {
    let label = xmp_label_for(decision, color_label);
    let trimmed_note = note.trim();
    if trimmed_note.is_empty() {
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmp:Rating=\"{rating}\" xmp:Label=\"{label}\" /></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
        )
    } else {
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmp:Rating=\"{rating}\" xmp:Label=\"{label}\"><dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>",
            xml_escape(trimmed_note)
        )
    }
}

fn write_dc_description(writer: &mut Writer<Cursor<Vec<u8>>>, note: &str) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("dc:description")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::Start(BytesStart::new("rdf:Alt")))
        .map_err(|e| e.to_string())?;
    let mut li = BytesStart::new("rdf:li");
    li.push_attribute(("xml:lang", "x-default"));
    writer
        .write_event(Event::Start(li))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::Text(BytesText::new(note)))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("rdf:li")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("rdf:Alt")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("dc:description")))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn is_rdf_description(name: &str) -> bool {
    name == "rdf:Description" || name == "Description"
}

fn is_xmp_rating_tag(name: &str) -> bool {
    name == "xmp:Rating" || name == "xap:Rating"
}

fn is_xmp_label_tag(name: &str) -> bool {
    name == "xmp:Label" || name == "xap:Label"
}

fn is_dc_description_tag(name: &str) -> bool {
    name == "dc:description"
}

fn rebuild_description_start(
    element: &BytesStart<'_>,
    is_primary: bool,
    rating_str: &str,
    label: &str,
    need_dc_ns: bool,
) -> Result<BytesStart<'static>, String> {
    let mut rebuilt = BytesStart::new(element.name().as_ref().to_owned());
    let mut has_xmp_ns = false;
    let mut has_dc_ns = false;

    for attr in element.attributes() {
        let attr = attr.map_err(|error| error.to_string())?;
        let key = attr.key.as_ref();
        if key == "xmlns:xmp" {
            has_xmp_ns = true;
        } else if key == "xmlns:dc" {
            has_dc_ns = true;
        }
        if is_xmp_rating_tag(key) || is_xmp_label_tag(key) {
            continue;
        }
        let val = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| error.to_string())?;
        rebuilt.push_attribute((key, val.as_ref()));
    }

    if is_primary {
        if !has_xmp_ns {
            rebuilt.push_attribute(("xmlns:xmp", "http://ns.adobe.com/xap/1.0/"));
        }
        if need_dc_ns && !has_dc_ns {
            rebuilt.push_attribute(("xmlns:dc", "http://purl.org/dc/elements/1.1/"));
        }
        rebuilt.push_attribute(("xmp:Rating", rating_str));
        rebuilt.push_attribute(("xmp:Label", label));
    }

    Ok(rebuilt.into_owned())
}

fn merge_existing_xmp_xml(
    raw: &str,
    decision: &str,
    rating: u8,
    color_label: &str,
    note: &str,
) -> Result<Option<String>, String> {
    let label = xmp_label_for(decision, color_label);
    let rating_str = rating.to_string();
    let trimmed_note = note.trim();

    let mut reader = Reader::from_str(raw);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::with_capacity(raw.len() + 256)));

    let mut found_description = false;
    let mut primary_open = false;
    let mut primary_depth: usize = 0;
    let mut secondary_open = false;
    let mut secondary_depth: usize = 0;
    let mut skip_depth: usize = 0;
    let mut wrote_description = false;

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_owned();
                if skip_depth > 0 {
                    skip_depth += 1;
                    continue;
                }
                if !primary_open && !secondary_open && is_rdf_description(&name) {
                    if !found_description {
                        found_description = true;
                        primary_open = true;
                        primary_depth = 1;
                        let rebuilt = rebuild_description_start(
                            &e,
                            true,
                            &rating_str,
                            label,
                            !trimmed_note.is_empty(),
                        )?;
                        writer
                            .write_event(Event::Start(rebuilt))
                            .map_err(|err| err.to_string())?;
                    } else {
                        secondary_open = true;
                        secondary_depth = 1;
                        let rebuilt =
                            rebuild_description_start(&e, false, &rating_str, label, false)?;
                        writer
                            .write_event(Event::Start(rebuilt))
                            .map_err(|err| err.to_string())?;
                    }
                    continue;
                }
                if primary_open {
                    if primary_depth == 1
                        && (is_xmp_rating_tag(&name)
                            || is_xmp_label_tag(&name)
                            || (!trimmed_note.is_empty() && is_dc_description_tag(&name)))
                    {
                        if !trimmed_note.is_empty()
                            && is_dc_description_tag(&name)
                            && !wrote_description
                        {
                            write_dc_description(&mut writer, trimmed_note)?;
                            wrote_description = true;
                        }
                        skip_depth = 1;
                        continue;
                    }
                    primary_depth += 1;
                } else if secondary_open {
                    if secondary_depth == 1
                        && (is_xmp_rating_tag(&name)
                            || is_xmp_label_tag(&name)
                            || (!trimmed_note.is_empty() && is_dc_description_tag(&name)))
                    {
                        skip_depth = 1;
                        continue;
                    }
                    secondary_depth += 1;
                }
                writer
                    .write_event(Event::Start(e.into_owned()))
                    .map_err(|err| err.to_string())?;
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().to_owned();
                if skip_depth > 0 {
                    continue;
                }
                if !primary_open && !secondary_open && is_rdf_description(&name) {
                    if !found_description {
                        found_description = true;
                        let rebuilt = rebuild_description_start(
                            &e,
                            true,
                            &rating_str,
                            label,
                            !trimmed_note.is_empty(),
                        )?;
                        if trimmed_note.is_empty() {
                            writer
                                .write_event(Event::Empty(rebuilt))
                                .map_err(|err| err.to_string())?;
                        } else {
                            let tag_name = rebuilt.name().as_ref().to_owned();
                            writer
                                .write_event(Event::Start(rebuilt))
                                .map_err(|err| err.to_string())?;
                            write_dc_description(&mut writer, trimmed_note)?;
                            wrote_description = true;
                            writer
                                .write_event(Event::End(BytesEnd::new(tag_name)))
                                .map_err(|err| err.to_string())?;
                        }
                    } else {
                        let rebuilt =
                            rebuild_description_start(&e, false, &rating_str, label, false)?;
                        writer
                            .write_event(Event::Empty(rebuilt))
                            .map_err(|err| err.to_string())?;
                    }
                    continue;
                }
                if (primary_open && primary_depth == 1) || (secondary_open && secondary_depth == 1)
                {
                    if is_xmp_rating_tag(&name) || is_xmp_label_tag(&name) {
                        continue;
                    }
                    if primary_open
                        && primary_depth == 1
                        && !trimmed_note.is_empty()
                        && is_dc_description_tag(&name)
                    {
                        if !wrote_description {
                            write_dc_description(&mut writer, trimmed_note)?;
                            wrote_description = true;
                        }
                        continue;
                    }
                }
                writer
                    .write_event(Event::Empty(e.into_owned()))
                    .map_err(|err| err.to_string())?;
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                if primary_open {
                    primary_depth -= 1;
                    if primary_depth == 0 {
                        if !trimmed_note.is_empty() && !wrote_description {
                            write_dc_description(&mut writer, trimmed_note)?;
                            wrote_description = true;
                        }
                        primary_open = false;
                    }
                } else if secondary_open {
                    secondary_depth -= 1;
                    if secondary_depth == 0 {
                        secondary_open = false;
                    }
                }
                writer
                    .write_event(Event::End(e.into_owned()))
                    .map_err(|err| err.to_string())?;
            }
            Ok(event) => {
                if skip_depth > 0 {
                    continue;
                }
                writer
                    .write_event(event.into_owned())
                    .map_err(|err| err.to_string())?;
            }
            Err(error) => return Err(error.to_string()),
        }
    }

    if !found_description {
        return Ok(None);
    }
    let bytes = writer.into_inner().into_inner();
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| error.to_string())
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
    if let Some(raw) = existing {
        if let Ok(Some(merged)) = merge_existing_xmp_xml(raw, decision, rating, color_label, note) {
            return merged;
        }
    }
    build_fresh_xmp(decision, rating, color_label, note)
}

fn apply_xmp_label_value(
    raw_label: &str,
    decision: &mut Option<String>,
    color_label: &mut Option<String>,
) {
    let label_lower = raw_label.trim().to_ascii_lowercase();
    match label_lower.as_str() {
        "cadris keep" | "keep" | "pick" | "select" => *decision = Some("keep".to_string()),
        "cadris reject" | "reject" => *decision = Some("reject".to_string()),
        _ => {}
    }
    match label_lower.as_str() {
        "red" | "紅" => *color_label = Some("red".to_string()),
        "yellow" | "黃" => *color_label = Some("yellow".to_string()),
        "blue" | "藍" => *color_label = Some("blue".to_string()),
        "purple" | "紫" => *color_label = Some("purple".to_string()),
        _ => {}
    }
}

pub fn parse_xmp_metadata(
    content: &str,
) -> (Option<String>, Option<u8>, Option<String>, Option<String>) {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(false);

    let mut decision: Option<String> = None;
    let mut rating: Option<u8> = None;
    let mut color_label: Option<String> = None;
    let mut note: Option<String> = None;
    let mut note_is_default = false;

    let mut in_rating = false;
    let mut in_label = false;
    let mut in_dc_description = false;
    let mut in_rdf_li = false;
    let mut current_li_default = false;
    let mut text_buf = String::new();

    let inspect_description_attrs =
        |element: &BytesStart<'_>,
         decision: &mut Option<String>,
         rating: &mut Option<u8>,
         color_label: &mut Option<String>| {
            for attr in element.attributes().flatten() {
                let key = attr.key.as_ref();
                let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) else {
                    continue;
                };
                if is_xmp_rating_tag(key) {
                    if let Ok(parsed) = val.trim().parse::<u8>() {
                        *rating = Some(parsed.min(5));
                    }
                } else if is_xmp_label_tag(key) {
                    apply_xmp_label_value(val.as_ref(), decision, color_label);
                }
            }
        };

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_owned();
                if is_rdf_description(&name) {
                    inspect_description_attrs(&e, &mut decision, &mut rating, &mut color_label);
                } else if is_xmp_rating_tag(&name) {
                    in_rating = true;
                    text_buf.clear();
                } else if is_xmp_label_tag(&name) {
                    in_label = true;
                    text_buf.clear();
                } else if is_dc_description_tag(&name) {
                    in_dc_description = true;
                } else if in_dc_description && (name == "rdf:li" || name == "li") {
                    in_rdf_li = true;
                    text_buf.clear();
                    current_li_default = e.attributes().flatten().any(|attr| {
                        attr.key.as_ref() == "xml:lang"
                            && attr
                                .normalized_value(XmlVersion::Implicit1_0)
                                .is_ok_and(|value| value.eq_ignore_ascii_case("x-default"))
                    });
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().to_owned();
                if is_rdf_description(&name) {
                    inspect_description_attrs(&e, &mut decision, &mut rating, &mut color_label);
                }
            }
            Ok(Event::Text(e)) => {
                if in_rating || in_label || in_rdf_li {
                    text_buf.push_str(e.xml10_content().as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if in_rating || in_label || in_rdf_li {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        text_buf.push(ch);
                    } else if let Some(entity) = quick_xml::escape::resolve_xml_entity(e.as_ref()) {
                        text_buf.push_str(entity);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if in_rating || in_label || in_rdf_li {
                    text_buf.push_str(e.as_ref());
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().to_owned();
                if in_rating && is_xmp_rating_tag(&name) {
                    if let Ok(parsed) = text_buf.trim().parse::<u8>() {
                        rating = Some(parsed.min(5));
                    }
                    in_rating = false;
                    text_buf.clear();
                } else if in_label && is_xmp_label_tag(&name) {
                    apply_xmp_label_value(&text_buf, &mut decision, &mut color_label);
                    in_label = false;
                    text_buf.clear();
                } else if in_rdf_li && (name == "rdf:li" || name == "li") {
                    let trimmed = text_buf.trim();
                    if !trimmed.is_empty()
                        && (note.is_none() || (current_li_default && !note_is_default))
                    {
                        note = Some(trimmed.to_string());
                        note_is_default = current_li_default;
                    }
                    in_rdf_li = false;
                    current_li_default = false;
                    text_buf.clear();
                } else if in_dc_description && is_dc_description_tag(&name) {
                    in_dc_description = false;
                }
            }
            Err(_) => break,
            _ => {}
        }
    }

    (decision, rating, color_label, note)
}

pub fn read_export_rows(
    connection: &Connection,
    only_paths: Option<&[String]>,
) -> Result<Vec<ExportRow>, String> {
    // One bound JSON array keeps large selections below SQLite's parameter limit.
    let paths = only_paths
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| format!("無法整理匯出路徑：{error}"))?;
    let filter = if paths.is_some() {
        "WHERE p.relative_path IN (SELECT value FROM json_each(?1))"
    } else {
        ""
    };
    let mut statement = connection
        .prepare_cached(&format!(
            "SELECT p.relative_path, p.name, p.extension, p.camera, p.lens, p.captured_at, d.decision, d.rating, d.color_label, d.note
             FROM library_photos p LEFT JOIN decisions d ON d.relative_path = p.relative_path
             {filter} ORDER BY p.relative_path",
        ))
        .map_err(|error| format!("無法準備匯出：{error}"))?;
    let rows = statement
        .query_map(rusqlite::params_from_iter(paths), |row| {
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
            verify_safe_target_file(&destination)?;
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
            verify_safe_target_file(&destination)?;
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
    include_cleared: bool,
) -> Result<XmpSyncResult, String> {
    let canonical_root = fs::canonicalize(root).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
    let mut sidecars = BTreeMap::<PathBuf, (String, u8, String, String)>::new();
    let mut skipped = 0_usize;

    for row in rows {
        let has_metadata = row.decision != "unreviewed"
            || row.rating > 0
            || row.color_label != "none"
            || !row.note.trim().is_empty();
        if !has_metadata && !include_cleared {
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
            let parent = sidecar
                .parent()
                .ok_or_else(|| "無效的 XMP 路徑".to_string())?;
            let canonical_parent =
                fs::canonicalize(parent).map_err(|_| "找不到 XMP 所在目錄".to_string())?;
            if !canonical_parent.starts_with(&canonical_root) {
                return Err("拒絕寫入圖庫目錄之外的 XMP 檔案".into());
            }
            let file_name = sidecar
                .file_name()
                .ok_or_else(|| "無效的 XMP 檔案名稱".to_string())?;
            let safe_sidecar = canonical_parent.join(file_name);
            let existing = match fs::symlink_metadata(&safe_sidecar) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                        return Err("拒絕覆寫符號連結或非一般檔案".into());
                    }
                    read_bounded_regular_file(&safe_sidecar, MAX_XMP_READ_BYTES).ok()
                }
                Err(_) => None,
            };
            let merged =
                merge_xmp_content(existing.as_deref(), &decision, rating, &color_label, &note);
            let temp = canonical_parent.join(format!(
                ".{}.{}.tmp",
                file_name.to_string_lossy(),
                std::process::id()
            ));
            let _ = fs::remove_file(&temp);
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(|error| format!("建立暫存 XMP 失敗：{error}"))?;
            if let Err(error) = file.write_all(merged.as_bytes()).and_then(|_| file.flush()) {
                drop(file);
                let _ = fs::remove_file(&temp);
                return Err(format!("寫入暫存 XMP 失敗：{error}"));
            }
            drop(file);
            fs::rename(&temp, &safe_sidecar).map_err(|error| {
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
    let rows = read_export_rows(connection, None)?;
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
                let Ok(content) = read_bounded_regular_file(&sidecar, MAX_XMP_READ_BYTES) else {
                    continue;
                };
                let (decision, rating, color_label, note) = parse_xmp_metadata(&content);
                if decision.is_none() && rating.is_none() && color_label.is_none() && note.is_none()
                {
                    continue;
                }
                let bounded_note = note
                    .map(|value| value.chars().take(MAX_NOTE_CHARS).collect())
                    .unwrap_or(row.note);
                updates.push((
                    row.relative_path,
                    decision.unwrap_or(row.decision),
                    rating.unwrap_or(row.rating),
                    color_label.unwrap_or(row.color_label),
                    bounded_note,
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
            let raw = read_bounded_regular_file(path, MAX_JSON_IMPORT_BYTES)
                .map_err(|error| format!("無法讀取 JSON 檔案：{error}"))?;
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
                let note: String = entry
                    .get("note")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&existing.note)
                    .chars()
                    .take(MAX_NOTE_CHARS)
                    .collect();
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
    let rows = read_export_rows(connection, None)?;
    write_export_rows(rows, request)
}
