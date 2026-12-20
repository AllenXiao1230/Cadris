use crate::{
    core::{
        db::read_photo_named_people,
        paths::{library_photo_path, validate_relative_path},
        sync::read_native_finder_tags,
    },
    models::{ExportRequest, ImportDecisionsResult, PhotoIptc, XmpSyncResult},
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

#[derive(serde::Serialize)]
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
    pub keywords: Vec<String>,
    pub iptc: PhotoIptc,
}

#[derive(Clone, Default)]
pub struct XmpPayload {
    pub decision: String,
    pub rating: u8,
    pub color_label: String,
    pub note: String,
    pub keywords: Vec<String>,
    pub iptc: PhotoIptc,
}

impl XmpPayload {
    fn has_iptc_or_keywords(&self) -> bool {
        !self.keywords.is_empty()
            || self.iptc.creator.is_some()
            || self.iptc.copyright.is_some()
            || self.iptc.city.is_some()
            || self.iptc.country.is_some()
    }
}

fn decision_priority(decision: &str) -> u8 {
    match decision {
        "keep" => 2,
        "reject" => 1,
        _ => 0,
    }
}

// Same-stem RAW/JPEG share one sidecar. Merge complementary fields,
// never silently discard divergent free text or copyright metadata.
fn merge_pair(
    map: &mut BTreeMap<PathBuf, XmpPayload>,
    path: PathBuf,
    mut row: XmpPayload,
) -> Result<(), String> {
    let Some(old) = map.get_mut(&path) else {
        map.insert(path, row);
        return Ok(());
    };
    if (decision_priority(&row.decision), row.rating)
        > (decision_priority(&old.decision), old.rating)
    {
        std::mem::swap(old, &mut row);
    }
    if old.note.is_empty() {
        old.note = row.note;
    } else if !row.note.is_empty() && old.note != row.note {
        return Err("備註不同，請先統一配對檔資料".into());
    }
    if old.color_label == "none" {
        old.color_label = row.color_label;
    } else if row.color_label != "none" && row.color_label != old.color_label {
        return Err("色標不同，請先統一配對檔資料".into());
    }
    for (target, other, key) in [
        (&mut old.iptc.creator, row.iptc.creator, "作者"),
        (&mut old.iptc.copyright, row.iptc.copyright, "版權"),
        (&mut old.iptc.city, row.iptc.city, "城市"),
        (&mut old.iptc.country, row.iptc.country, "國家"),
    ] {
        if target.is_some() && other.is_some() && *target != other {
            return Err(format!("配對檔的{key}不同，請先確認"));
        }
        if target.is_none() {
            *target = other;
        }
    }
    for kw in row.keywords {
        if !old.keywords.contains(&kw) {
            old.keywords.push(kw)
        }
    }
    Ok(())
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

fn write_dc_bag(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    tag_name: &str,
    items: &[String],
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(tag_name)))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::Start(BytesStart::new("rdf:Bag")))
        .map_err(|e| e.to_string())?;
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        writer
            .write_event(Event::Start(BytesStart::new("rdf:li")))
            .map_err(|e| e.to_string())?;
        writer
            .write_event(Event::Text(BytesText::new(trimmed)))
            .map_err(|e| e.to_string())?;
        writer
            .write_event(Event::End(BytesEnd::new("rdf:li")))
            .map_err(|e| e.to_string())?;
    }
    writer
        .write_event(Event::End(BytesEnd::new("rdf:Bag")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new(tag_name)))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn write_dc_seq(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    tag_name: &str,
    value: &str,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(tag_name)))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::Start(BytesStart::new("rdf:Seq")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::Start(BytesStart::new("rdf:li")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::Text(BytesText::new(value)))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("rdf:li")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("rdf:Seq")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new(tag_name)))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn write_dc_alt(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    tag_name: &str,
    value: &str,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(tag_name)))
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
        .write_event(Event::Text(BytesText::new(value)))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("rdf:li")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new("rdf:Alt")))
        .map_err(|e| e.to_string())?;
    writer
        .write_event(Event::End(BytesEnd::new(tag_name)))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn write_dc_description(writer: &mut Writer<Cursor<Vec<u8>>>, note: &str) -> Result<(), String> {
    write_dc_alt(writer, "dc:description", note)
}

fn build_fresh_xmp_payload(payload: &XmpPayload) -> String {
    let label = xmp_label_for(&payload.decision, &payload.color_label);
    let trimmed_note = payload.note.trim();
    let has_hierarchical = payload.keywords.iter().any(|kw| kw.contains('|'));
    let has_photoshop = payload.iptc.city.is_some() || payload.iptc.country.is_some();

    let mut attrs =
        "xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\""
            .to_string();
    if has_hierarchical {
        attrs.push_str(" xmlns:lr=\"http://ns.adobe.com/lightroom/1.0/\"");
    }
    if has_photoshop {
        attrs.push_str(" xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"");
    }
    attrs.push_str(&format!(
        " xmp:Rating=\"{}\" xmp:Label=\"{label}\"",
        payload.rating
    ));
    if let Some(ref city) = payload.iptc.city {
        attrs.push_str(&format!(" photoshop:City=\"{}\"", xml_escape(city)));
    }
    if let Some(ref country) = payload.iptc.country {
        attrs.push_str(&format!(" photoshop:Country=\"{}\"", xml_escape(country)));
    }

    let mut body = String::new();
    if !trimmed_note.is_empty() {
        body.push_str(&format!(
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>",
            xml_escape(trimmed_note)
        ));
    }
    if !payload.keywords.is_empty() {
        let flat: Vec<String> = payload
            .keywords
            .iter()
            .filter_map(|kw| kw.split('|').next_back().map(str::trim))
            .filter(|s| !s.is_empty())
            .map(xml_escape)
            .collect();
        if !flat.is_empty() {
            body.push_str("<dc:subject><rdf:Bag>");
            for item in &flat {
                body.push_str(&format!("<rdf:li>{item}</rdf:li>"));
            }
            body.push_str("</rdf:Bag></dc:subject>");
        }
        if has_hierarchical {
            body.push_str("<lr:hierarchicalSubject><rdf:Bag>");
            for item in &payload.keywords {
                let trimmed = item.trim();
                if !trimmed.is_empty() {
                    body.push_str(&format!("<rdf:li>{}</rdf:li>", xml_escape(trimmed)));
                }
            }
            body.push_str("</rdf:Bag></lr:hierarchicalSubject>");
        }
    }
    if let Some(ref creator) = payload.iptc.creator {
        body.push_str(&format!(
            "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>",
            xml_escape(creator)
        ));
    }
    if let Some(ref rights) = payload.iptc.copyright {
        body.push_str(&format!(
            "<dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:rights>",
            xml_escape(rights)
        ));
    }

    if body.is_empty() {
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description {attrs} /></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
        )
    } else {
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description {attrs}>{body}</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
        )
    }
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

fn is_dc_subject_tag(name: &str) -> bool {
    name == "dc:subject"
}

fn is_lr_hierarchical_subject_tag(name: &str) -> bool {
    name == "lr:hierarchicalSubject"
}

fn is_dc_creator_tag(name: &str) -> bool {
    name == "dc:creator"
}

fn is_dc_rights_tag(name: &str) -> bool {
    name == "dc:rights"
}

fn is_photoshop_city_tag(name: &str) -> bool {
    name == "photoshop:City"
}

fn is_photoshop_country_tag(name: &str) -> bool {
    name == "photoshop:Country"
}

fn rebuild_description_start(
    element: &BytesStart<'_>,
    is_primary: bool,
    rating_str: &str,
    label: &str,
    payload: &XmpPayload,
) -> Result<BytesStart<'static>, String> {
    let mut rebuilt = BytesStart::new(element.name().as_ref().to_owned());
    let mut has_xmp_ns = false;
    let mut has_dc_ns = false;
    let mut has_lr_ns = false;
    let mut has_photoshop_ns = false;

    let need_dc_ns = !payload.note.trim().is_empty()
        || !payload.keywords.is_empty()
        || payload.iptc.creator.is_some()
        || payload.iptc.copyright.is_some();
    let need_lr_ns = payload.keywords.iter().any(|kw| kw.contains('|'));
    let need_photoshop_ns = payload.iptc.city.is_some() || payload.iptc.country.is_some();

    for attr in element.attributes() {
        let attr = attr.map_err(|error| error.to_string())?;
        let key = attr.key.as_ref();
        if key == "xmlns:xmp" {
            has_xmp_ns = true;
        } else if key == "xmlns:dc" {
            has_dc_ns = true;
        } else if key == "xmlns:lr" {
            has_lr_ns = true;
        } else if key == "xmlns:photoshop" {
            has_photoshop_ns = true;
        }
        if is_xmp_rating_tag(key)
            || is_xmp_label_tag(key)
            || (payload.iptc.city.is_some() && is_photoshop_city_tag(key))
            || (payload.iptc.country.is_some() && is_photoshop_country_tag(key))
        {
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
        if need_lr_ns && !has_lr_ns {
            rebuilt.push_attribute(("xmlns:lr", "http://ns.adobe.com/lightroom/1.0/"));
        }
        if need_photoshop_ns && !has_photoshop_ns {
            rebuilt.push_attribute(("xmlns:photoshop", "http://ns.adobe.com/photoshop/1.0/"));
        }
        rebuilt.push_attribute(("xmp:Rating", rating_str));
        rebuilt.push_attribute(("xmp:Label", label));
        if let Some(ref city) = payload.iptc.city {
            rebuilt.push_attribute(("photoshop:City", city.as_str()));
        }
        if let Some(ref country) = payload.iptc.country {
            rebuilt.push_attribute(("photoshop:Country", country.as_str()));
        }
    }

    Ok(rebuilt.into_owned())
}

fn write_remaining_xmp_children(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    payload: &XmpPayload,
    wrote_description: &mut bool,
    wrote_subject: &mut bool,
    wrote_hierarchical: &mut bool,
    wrote_creator: &mut bool,
    wrote_rights: &mut bool,
) -> Result<(), String> {
    let trimmed_note = payload.note.trim();
    if !trimmed_note.is_empty() && !*wrote_description {
        write_dc_description(writer, trimmed_note)?;
        *wrote_description = true;
    }
    if !payload.keywords.is_empty() && !*wrote_subject {
        let flat: Vec<String> = payload
            .keywords
            .iter()
            .filter_map(|kw| kw.split('|').next_back().map(str::trim))
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        if !flat.is_empty() {
            write_dc_bag(writer, "dc:subject", &flat)?;
        }
        *wrote_subject = true;
    }
    if payload.keywords.iter().any(|kw| kw.contains('|')) && !*wrote_hierarchical {
        write_dc_bag(writer, "lr:hierarchicalSubject", &payload.keywords)?;
        *wrote_hierarchical = true;
    }
    if let Some(ref creator) = payload.iptc.creator {
        if !*wrote_creator {
            write_dc_seq(writer, "dc:creator", creator)?;
            *wrote_creator = true;
        }
    }
    if let Some(ref rights) = payload.iptc.copyright {
        if !*wrote_rights {
            write_dc_alt(writer, "dc:rights", rights)?;
            *wrote_rights = true;
        }
    }
    Ok(())
}

fn merge_existing_xmp_xml(raw: &str, payload: &XmpPayload) -> Result<Option<String>, String> {
    let label = xmp_label_for(&payload.decision, &payload.color_label);
    let rating_str = payload.rating.to_string();
    let trimmed_note = payload.note.trim();
    let has_keywords = !payload.keywords.is_empty();
    let has_hierarchical = payload.keywords.iter().any(|kw| kw.contains('|'));
    let has_children = !trimmed_note.is_empty()
        || has_keywords
        || payload.iptc.creator.is_some()
        || payload.iptc.copyright.is_some();

    let mut reader = Reader::from_str(raw);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::with_capacity(raw.len() + 512)));

    let mut depth = 0usize;
    let mut found_description = false;
    let mut primary_open = false;
    let mut primary_depth: usize = 0;
    let mut secondary_open = false;
    let mut secondary_depth: usize = 0;
    let mut skip_depth: usize = 0;
    let mut wrote_description = false;
    let mut wrote_subject = false;
    let mut wrote_hierarchical = false;
    let mut wrote_creator = false;
    let mut wrote_rights = false;

    let should_replace_child = |name: &str| -> bool {
        is_xmp_rating_tag(name)
            || is_xmp_label_tag(name)
            || (!trimmed_note.is_empty() && is_dc_description_tag(name))
            || (has_keywords && is_dc_subject_tag(name))
            || (has_hierarchical && is_lr_hierarchical_subject_tag(name))
            || (payload.iptc.creator.is_some() && is_dc_creator_tag(name))
            || (payload.iptc.copyright.is_some() && is_dc_rights_tag(name))
            || (payload.iptc.city.is_some() && is_photoshop_city_tag(name))
            || (payload.iptc.country.is_some() && is_photoshop_country_tag(name))
    };

    loop {
        match reader.read_event() {
            Ok(Event::Eof) if depth != 0 => return Err("XMP 結構不完整，已保留原檔".into()),
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                depth += 1;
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
                        let rebuilt =
                            rebuild_description_start(&e, true, &rating_str, label, payload)?;
                        writer
                            .write_event(Event::Start(rebuilt))
                            .map_err(|err| err.to_string())?;
                    } else {
                        secondary_open = true;
                        secondary_depth = 1;
                        let rebuilt =
                            rebuild_description_start(&e, false, &rating_str, label, payload)?;
                        writer
                            .write_event(Event::Start(rebuilt))
                            .map_err(|err| err.to_string())?;
                    }
                    continue;
                }
                if primary_open {
                    if primary_depth == 1 && should_replace_child(&name) {
                        if !trimmed_note.is_empty()
                            && is_dc_description_tag(&name)
                            && !wrote_description
                        {
                            write_dc_description(&mut writer, trimmed_note)?;
                            wrote_description = true;
                        } else if has_keywords && is_dc_subject_tag(&name) && !wrote_subject {
                            let flat: Vec<String> = payload
                                .keywords
                                .iter()
                                .filter_map(|kw| kw.split('|').next_back().map(str::trim))
                                .filter(|s| !s.is_empty())
                                .map(ToString::to_string)
                                .collect();
                            if !flat.is_empty() {
                                write_dc_bag(&mut writer, "dc:subject", &flat)?;
                            }
                            wrote_subject = true;
                        } else if has_hierarchical
                            && is_lr_hierarchical_subject_tag(&name)
                            && !wrote_hierarchical
                        {
                            write_dc_bag(&mut writer, "lr:hierarchicalSubject", &payload.keywords)?;
                            wrote_hierarchical = true;
                        } else if let Some(ref creator) = payload.iptc.creator {
                            if is_dc_creator_tag(&name) && !wrote_creator {
                                write_dc_seq(&mut writer, "dc:creator", creator)?;
                                wrote_creator = true;
                            }
                        } else if let Some(ref rights) = payload.iptc.copyright {
                            if is_dc_rights_tag(&name) && !wrote_rights {
                                write_dc_alt(&mut writer, "dc:rights", rights)?;
                                wrote_rights = true;
                            }
                        }
                        skip_depth = 1;
                        continue;
                    }
                    primary_depth += 1;
                } else if secondary_open {
                    if secondary_depth == 1 && should_replace_child(&name) {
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
                        let rebuilt =
                            rebuild_description_start(&e, true, &rating_str, label, payload)?;
                        if !has_children {
                            writer
                                .write_event(Event::Empty(rebuilt))
                                .map_err(|err| err.to_string())?;
                        } else {
                            let tag_name = rebuilt.name().as_ref().to_owned();
                            writer
                                .write_event(Event::Start(rebuilt))
                                .map_err(|err| err.to_string())?;
                            write_remaining_xmp_children(
                                &mut writer,
                                payload,
                                &mut wrote_description,
                                &mut wrote_subject,
                                &mut wrote_hierarchical,
                                &mut wrote_creator,
                                &mut wrote_rights,
                            )?;
                            writer
                                .write_event(Event::End(BytesEnd::new(tag_name)))
                                .map_err(|err| err.to_string())?;
                        }
                    } else {
                        let rebuilt =
                            rebuild_description_start(&e, false, &rating_str, label, payload)?;
                        writer
                            .write_event(Event::Empty(rebuilt))
                            .map_err(|err| err.to_string())?;
                    }
                    continue;
                }
                if ((primary_open && primary_depth == 1)
                    || (secondary_open && secondary_depth == 1))
                    && should_replace_child(&name)
                {
                    continue;
                }
                writer
                    .write_event(Event::Empty(e.into_owned()))
                    .map_err(|err| err.to_string())?;
            }
            Ok(Event::End(e)) => {
                depth = depth.checked_sub(1).ok_or("XMP 標籤不完整")?;
                if skip_depth > 0 {
                    skip_depth -= 1;
                    continue;
                }
                if primary_open {
                    primary_depth -= 1;
                    if primary_depth == 0 {
                        write_remaining_xmp_children(
                            &mut writer,
                            payload,
                            &mut wrote_description,
                            &mut wrote_subject,
                            &mut wrote_hierarchical,
                            &mut wrote_creator,
                            &mut wrote_rights,
                        )?;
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

pub fn merge_xmp_content_full(existing: Option<&str>, payload: &XmpPayload) -> String {
    if let Some(raw) = existing {
        if let Ok(Some(merged)) = merge_existing_xmp_xml(raw, payload) {
            return merged;
        }
    }
    build_fresh_xmp_payload(payload)
}

/// Safely creates or merges `xmp:Rating`, `xmp:Label`, and `dc:description` inside an XMP sidecar
/// while preserving all existing Adobe Camera Raw / Lightroom / Capture One / IPTC tags.
#[cfg(test)]
pub fn merge_xmp_content(
    existing: Option<&str>,
    decision: &str,
    rating: u8,
    color_label: &str,
    note: &str,
) -> String {
    let payload = XmpPayload {
        decision: decision.to_string(),
        rating,
        color_label: color_label.to_string(),
        note: note.to_string(),
        keywords: Vec::new(),
        iptc: PhotoIptc::default(),
    };
    merge_xmp_content_full(existing, &payload)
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

#[derive(Default)]
pub struct ParsedXmpMetadata {
    pub decision: Option<String>,
    pub rating: Option<u8>,
    pub color_label: Option<String>,
    pub note: Option<String>,
    pub keywords: Vec<String>,
    pub iptc: PhotoIptc,
}

pub fn parse_xmp_metadata_full(content: &str) -> ParsedXmpMetadata {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(false);

    let mut result = ParsedXmpMetadata::default();
    let mut note_is_default = false;
    let mut hierarchical_keywords: Vec<String> = Vec::new();

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ActiveContainer {
        None,
        Description,
        Subject,
        HierarchicalSubject,
        Creator,
        Rights,
    }

    let mut in_rating = false;
    let mut in_label = false;
    let mut in_city = false;
    let mut in_country = false;
    let mut container = ActiveContainer::None;
    let mut in_rdf_li = false;
    let mut current_li_default = false;
    let mut text_buf = String::new();

    let inspect_description_attrs = |element: &BytesStart<'_>, result: &mut ParsedXmpMetadata| {
        for attr in element.attributes().flatten() {
            let key = attr.key.as_ref();
            let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) else {
                continue;
            };
            let val_str = val.trim();
            if is_xmp_rating_tag(key) {
                if let Ok(parsed) = val_str.parse::<u8>() {
                    result.rating = Some(parsed.min(5));
                }
            } else if is_xmp_label_tag(key) {
                apply_xmp_label_value(val_str, &mut result.decision, &mut result.color_label);
            } else if is_photoshop_city_tag(key) && !val_str.is_empty() {
                result.iptc.city = Some(val_str.chars().take(256).collect());
            } else if is_photoshop_country_tag(key) && !val_str.is_empty() {
                result.iptc.country = Some(val_str.chars().take(256).collect());
            }
        }
    };

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_owned();
                if is_rdf_description(&name) {
                    inspect_description_attrs(&e, &mut result);
                } else if is_xmp_rating_tag(&name) {
                    in_rating = true;
                    text_buf.clear();
                } else if is_xmp_label_tag(&name) {
                    in_label = true;
                    text_buf.clear();
                } else if is_photoshop_city_tag(&name) {
                    in_city = true;
                    text_buf.clear();
                } else if is_photoshop_country_tag(&name) {
                    in_country = true;
                    text_buf.clear();
                } else if is_dc_description_tag(&name) {
                    container = ActiveContainer::Description;
                } else if is_dc_subject_tag(&name) {
                    container = ActiveContainer::Subject;
                } else if is_lr_hierarchical_subject_tag(&name) {
                    container = ActiveContainer::HierarchicalSubject;
                } else if is_dc_creator_tag(&name) {
                    container = ActiveContainer::Creator;
                } else if is_dc_rights_tag(&name) {
                    container = ActiveContainer::Rights;
                } else if container != ActiveContainer::None && (name == "rdf:li" || name == "li") {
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
                    inspect_description_attrs(&e, &mut result);
                }
            }
            Ok(Event::Text(e)) => {
                if in_rating || in_label || in_city || in_country || in_rdf_li {
                    text_buf.push_str(e.xml10_content().as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if in_rating || in_label || in_city || in_country || in_rdf_li {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        text_buf.push(ch);
                    } else if let Some(entity) = quick_xml::escape::resolve_xml_entity(e.as_ref()) {
                        text_buf.push_str(entity);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if in_rating || in_label || in_city || in_country || in_rdf_li {
                    text_buf.push_str(e.as_ref());
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().to_owned();
                if in_rating && is_xmp_rating_tag(&name) {
                    if let Ok(parsed) = text_buf.trim().parse::<u8>() {
                        result.rating = Some(parsed.min(5));
                    }
                    in_rating = false;
                    text_buf.clear();
                } else if in_label && is_xmp_label_tag(&name) {
                    apply_xmp_label_value(&text_buf, &mut result.decision, &mut result.color_label);
                    in_label = false;
                    text_buf.clear();
                } else if in_city && is_photoshop_city_tag(&name) {
                    let trimmed = text_buf.trim();
                    if !trimmed.is_empty() {
                        result.iptc.city = Some(trimmed.chars().take(256).collect());
                    }
                    in_city = false;
                    text_buf.clear();
                } else if in_country && is_photoshop_country_tag(&name) {
                    let trimmed = text_buf.trim();
                    if !trimmed.is_empty() {
                        result.iptc.country = Some(trimmed.chars().take(256).collect());
                    }
                    in_country = false;
                    text_buf.clear();
                } else if in_rdf_li && (name == "rdf:li" || name == "li") {
                    let trimmed = text_buf.trim();
                    if !trimmed.is_empty() {
                        match container {
                            ActiveContainer::Description => {
                                if result.note.is_none() || (current_li_default && !note_is_default)
                                {
                                    result.note = Some(trimmed.to_string());
                                    note_is_default = current_li_default;
                                }
                            }
                            ActiveContainer::Subject => {
                                let kw: String = trimmed.chars().take(128).collect();
                                if result.keywords.len() < 64
                                    && !result.keywords.iter().any(|k| k.eq_ignore_ascii_case(&kw))
                                {
                                    result.keywords.push(kw);
                                }
                            }
                            ActiveContainer::HierarchicalSubject => {
                                let kw: String = trimmed.chars().take(128).collect();
                                if hierarchical_keywords.len() < 64
                                    && !hierarchical_keywords
                                        .iter()
                                        .any(|k| k.eq_ignore_ascii_case(&kw))
                                {
                                    hierarchical_keywords.push(kw);
                                }
                            }
                            ActiveContainer::Creator => {
                                if result.iptc.creator.is_none() {
                                    result.iptc.creator = Some(trimmed.chars().take(256).collect());
                                }
                            }
                            ActiveContainer::Rights => {
                                if result.iptc.copyright.is_none() || current_li_default {
                                    result.iptc.copyright =
                                        Some(trimmed.chars().take(256).collect());
                                }
                            }
                            ActiveContainer::None => {}
                        }
                    }
                    in_rdf_li = false;
                    current_li_default = false;
                    text_buf.clear();
                } else if (container == ActiveContainer::Description
                    && is_dc_description_tag(&name))
                    || (container == ActiveContainer::Subject && is_dc_subject_tag(&name))
                    || (container == ActiveContainer::HierarchicalSubject
                        && is_lr_hierarchical_subject_tag(&name))
                    || (container == ActiveContainer::Creator && is_dc_creator_tag(&name))
                    || (container == ActiveContainer::Rights && is_dc_rights_tag(&name))
                {
                    container = ActiveContainer::None;
                }
            }
            Err(_) => break,
            _ => {}
        }
    }

    if !hierarchical_keywords.is_empty() {
        result.keywords = hierarchical_keywords;
    }
    result
}

#[cfg(test)]
pub fn parse_xmp_metadata(
    content: &str,
) -> (Option<String>, Option<u8>, Option<String>, Option<String>) {
    let parsed = parse_xmp_metadata_full(content);
    (
        parsed.decision,
        parsed.rating,
        parsed.color_label,
        parsed.note,
    )
}

pub fn read_export_rows(
    connection: &Connection,
    only_paths: Option<&[String]>,
) -> Result<Vec<ExportRow>, String> {
    read_export_rows_with_people(connection, only_paths, false)
}

/// Include every sibling sharing a sidecar. Use the path index for the common
/// one-photo auto-save instead of deserializing the entire library.
pub fn read_xmp_rows(
    connection: &Connection,
    selected: Option<&[String]>,
    include_people: bool,
) -> Result<Vec<ExportRow>, String> {
    let Some(selected) = selected else {
        return read_export_rows_with_people(connection, None, include_people);
    };
    let stems: std::collections::HashSet<_> = selected
        .iter()
        .filter_map(|path| path.rsplit_once('.').map(|(stem, _)| stem))
        .collect();
    let mut query = connection
        .prepare_cached(
            "SELECT relative_path FROM library_photos WHERE relative_path>=?1 AND relative_path<?2",
        )
        .map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    for stem in stems {
        // Under SQLite's binary collation, '/' follows '.' immediately.
        let rows = query
            .query_map([format!("{stem}."), format!("{stem}/")], |r| {
                r.get::<_, String>(0)
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let path = row.map_err(|e| e.to_string())?;
            if path.rsplit_once('.').is_some_and(|(key, _)| key == stem) {
                paths.push(path);
            }
        }
    }
    read_export_rows_with_people(connection, Some(&paths), include_people)
}

pub fn read_export_rows_with_people(
    connection: &Connection,
    only_paths: Option<&[String]>,
    include_named_people: bool,
) -> Result<Vec<ExportRow>, String> {
    let named_people = if include_named_people {
        read_photo_named_people(connection)?
    } else {
        std::collections::HashMap::new()
    };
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
            "SELECT p.relative_path, p.name, p.extension, p.camera, p.lens, p.captured_at,
                    d.decision, d.rating, d.color_label, d.note, d.keywords_json, d.iptc_json
             FROM library_photos p LEFT JOIN decisions d ON d.relative_path = p.relative_path
             {filter} ORDER BY p.relative_path",
        ))
        .map_err(|error| format!("無法準備匯出：{error}"))?;
    let mut rows = statement
        .query_map(rusqlite::params_from_iter(paths), |row| {
            let kw_raw = row.get::<_, Option<String>>(10)?.unwrap_or_default();
            let iptc_raw = row.get::<_, Option<String>>(11)?.unwrap_or_default();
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
                keywords: serde_json::from_str::<Vec<String>>(&kw_raw).unwrap_or_default(),
                iptc: serde_json::from_str::<PhotoIptc>(&iptc_raw).unwrap_or_default(),
            })
        })
        .map_err(|error| format!("無法讀取匯出資料：{error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("無法讀取匯出資料：{error}"))?;

    if !named_people.is_empty() {
        for row in &mut rows {
            if let Some(people) = named_people.get(&row.relative_path) {
                for person in people {
                    if row.keywords.len() >= 64 {
                        break;
                    }
                    if !row
                        .keywords
                        .iter()
                        .any(|existing| existing.eq_ignore_ascii_case(person))
                    {
                        row.keywords.push(person.clone());
                    }
                }
            }
        }
    }
    Ok(rows)
}

pub fn write_export_rows(rows: Vec<ExportRow>, request: ExportRequest) -> Result<(), String> {
    let destination = PathBuf::from(request.destination);
    match request.format.as_str() {
        "csv" => {
            verify_safe_target_file(&destination)?;
            let mut content = String::from(
                "relative_path,name,extension,camera,lens,captured_at,decision,rating,color_label,note,keywords,creator,copyright,city,country\n",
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
                        row.keywords.join("; "),
                        row.iptc.creator.unwrap_or_default(),
                        row.iptc.copyright.unwrap_or_default(),
                        row.iptc.city.unwrap_or_default(),
                        row.iptc.country.unwrap_or_default(),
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
                        "note": row.note,
                        "keywords": row.keywords,
                        "iptc": row.iptc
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
            let mut sidecars = BTreeMap::<PathBuf, XmpPayload>::new();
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
                merge_pair(
                    &mut sidecars,
                    sidecar,
                    XmpPayload {
                        decision: row.decision,
                        rating: row.rating,
                        color_label: row.color_label,
                        note: row.note,
                        keywords: row.keywords,
                        iptc: row.iptc,
                    },
                )
                .map_err(|e| format!("{}：{e}", row.relative_path))?;
            }
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::create_dir(&destination)
                .map_err(|error| format!("無法建立 XMP 輸出資料夾：{error}"))?;
            let root = destination.canonicalize().map_err(|e| e.to_string())?;
            for (sidecar, payload) in sidecars {
                let parent = sidecar
                    .parent()
                    .and_then(|p| p.strip_prefix(&destination).ok())
                    .ok_or("無效的 XMP 目的地")?;
                let dir = crate::core::paths::ensure_destination_parent(&root, parent)?;
                let target = dir.join(sidecar.file_name().ok_or("無效的 XMP 檔名")?);
                let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
                temp.write_all(merge_xmp_content_full(None, &payload).as_bytes())
                    .and_then(|_| temp.as_file().sync_all())
                    .and_then(|_| crate::core::paths::persist_named_temp_noclobber(temp, &target))
                    .map_err(|e| format!("無法寫入 XMP：{e}"))?;
            }
        }
        _ => return Err("不支援的匯出格式".into()),
    }
    Ok(())
}

/// Safely writes or merges sibling `<stem>.xmp` sidecar files directly inside the photo library.
/// Never touches original RAW/JPEG bytes; writes atomically via `.xmp.tmp` + rename.
#[cfg(test)]
pub fn sync_inplace_xmp_sidecars(
    root: &Path,
    rows: Vec<ExportRow>,
    include_cleared: bool,
) -> Result<XmpSyncResult, String> {
    sync_checked(root, rows, include_cleared, None)
}
pub fn sync_checked(
    root: &Path,
    rows: Vec<ExportRow>,
    include_cleared: bool,
    expected: Option<&str>,
) -> Result<XmpSyncResult, String> {
    let canonical_root = fs::canonicalize(root).map_err(|_| "找不到目前圖庫資料夾".to_string())?;
    let mut sidecars = BTreeMap::<PathBuf, XmpPayload>::new();
    let mut skipped = 0_usize;

    let mut inputs = BTreeMap::<PathBuf, Vec<String>>::new();
    let mut conflicts = BTreeMap::new();
    let mut retry_paths = Vec::new();

    for row in rows {
        let payload = XmpPayload {
            decision: row.decision,
            rating: row.rating,
            color_label: row.color_label,
            note: row.note,
            keywords: row.keywords,
            iptc: row.iptc,
        };
        let has_metadata = payload.decision != "unreviewed"
            || payload.rating > 0
            || payload.color_label != "none"
            || !payload.note.trim().is_empty()
            || payload.has_iptc_or_keywords();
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
        inputs
            .entry(sidecar.clone())
            .or_default()
            .push(row.relative_path);
        if let Err(e) = merge_pair(&mut sidecars, sidecar.clone(), payload) {
            conflicts.insert(sidecar, e);
        }
    }

    let mut written = 0_usize;
    let mut failed = Vec::new();
    for (sidecar, payload) in sidecars {
        let mut unchanged = false;
        let write_attempt: Result<(), String> = (|| {
            if let Some(error) = conflicts.remove(&sidecar) {
                return Err(error);
            }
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
                    Some(read_bounded_regular_file(
                        &safe_sidecar,
                        MAX_XMP_READ_BYTES,
                    )?)
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("無法檢查 XMP：{e}")),
            };
            if let Some(hash) = expected {
                let current = existing.as_ref().map_or_else(
                    || "missing".to_string(),
                    |raw| blake3::hash(raw.as_bytes()).to_hex().to_string(),
                );
                if hash != current {
                    return Err("XMP 在預覽後已變更".into());
                }
            }
            let merged = match &existing {
                Some(raw) => merge_existing_xmp_xml(raw, &payload)?
                    .ok_or("既有 XMP 缺少可合併的描述，已保留原檔")?,
                None => build_fresh_xmp_payload(&payload),
            };
            if expected.is_some() && existing.as_deref() == Some(merged.as_str()) {
                unchanged = true;
                return Ok(());
            }
            let mut temp = tempfile::NamedTempFile::new_in(&canonical_parent)
                .map_err(|e| format!("建立暫存 XMP 失敗：{e}"))?;
            temp.write_all(merged.as_bytes())
                .and_then(|_| temp.as_file().sync_all())
                .map_err(|e| format!("寫入暫存 XMP 失敗：{e}"))?;
            if let Some(raw) = existing {
                if read_bounded_regular_file(&safe_sidecar, MAX_XMP_READ_BYTES)? != raw {
                    return Err("XMP 在寫入前已變更，請重新同步".into());
                }
                temp.persist(&safe_sidecar)
                    .map_err(|e| format!("更新 XMP 失敗：{e}"))?;
            } else {
                crate::core::paths::persist_named_temp_noclobber(temp, &safe_sidecar)
                    .map_err(|e| format!("建立 XMP 失敗：{e}"))?;
            }
            Ok(())
        })();
        match write_attempt {
            Ok(()) if unchanged => skipped += 1,
            Ok(()) => written += 1,
            Err(error) => {
                retry_paths.extend(inputs.remove(&sidecar).unwrap_or_default());
                failed.push(format!("{}: {error}", sidecar.display()));
            }
        }
    }

    Ok(XmpSyncResult {
        retry_paths,
        written,
        skipped,
        failed,
    })
}

struct ImportedDecisionRow {
    relative_path: String,
    decision: String,
    rating: u8,
    color_label: String,
    note: String,
    keywords: Vec<String>,
    iptc: PhotoIptc,
}

pub fn import_external_decisions_impl(
    connection: &mut Connection,
    root: &Path,
    source: &str,
    json_path: Option<&Path>,
    only_unreviewed: bool,
) -> Result<ImportDecisionsResult, String> {
    let rows = read_export_rows(connection, None)?;
    let mut updates: Vec<ImportedDecisionRow> = Vec::new();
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
                let parsed = parse_xmp_metadata_full(&content);
                let has_iptc = parsed.iptc.creator.is_some()
                    || parsed.iptc.copyright.is_some()
                    || parsed.iptc.city.is_some()
                    || parsed.iptc.country.is_some();
                if parsed.decision.is_none()
                    && parsed.rating.is_none()
                    && parsed.color_label.is_none()
                    && parsed.note.is_none()
                    && parsed.keywords.is_empty()
                    && !has_iptc
                {
                    continue;
                }
                let bounded_note = parsed
                    .note
                    .map(|value| value.chars().take(MAX_NOTE_CHARS).collect())
                    .unwrap_or(row.note);
                let next_keywords = if parsed.keywords.is_empty() {
                    row.keywords
                } else {
                    parsed.keywords
                };
                let next_iptc = PhotoIptc {
                    creator: parsed.iptc.creator.or(row.iptc.creator),
                    copyright: parsed.iptc.copyright.or(row.iptc.copyright),
                    city: parsed.iptc.city.or(row.iptc.city),
                    country: parsed.iptc.country.or(row.iptc.country),
                };
                updates.push(ImportedDecisionRow {
                    relative_path: row.relative_path,
                    decision: parsed.decision.unwrap_or(row.decision),
                    rating: parsed.rating.unwrap_or(row.rating),
                    color_label: parsed.color_label.unwrap_or(row.color_label),
                    note: bounded_note,
                    keywords: next_keywords,
                    iptc: next_iptc,
                });
            }
        }
        "finder" => {
            if !cfg!(target_os = "macos") {
                return Err("此平台無法讀取 Finder 標籤".into());
            }
            for row in rows {
                if only_unreviewed
                    && (row.decision != "unreviewed" || row.color_label != "none" || row.rating > 0)
                {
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
                let mut stars = row.rating;
                for tag in tags {
                    let name = tag.split('\n').next().unwrap_or(&tag);
                    match name {
                        name if name.strip_prefix("Cadris: ").is_some_and(|v| {
                            (1..=5).contains(&v.chars().count()) && v.chars().all(|c| c == '★')
                        }) =>
                        {
                            stars = name.matches('★').count() as u8
                        }
                        "Cadris: Keep" => next_decision = "keep".into(),
                        "Cadris: Reject" => next_decision = "reject".into(),
                        "Cadris: Red" | "Red" | "紅色" => next_color = "red".into(),
                        "Cadris: Yellow" | "Yellow" | "黃色" => next_color = "yellow".into(),
                        "Cadris: Blue" | "Blue" | "藍色" => next_color = "blue".into(),
                        "Cadris: Purple" | "Purple" | "紫色" => next_color = "purple".into(),
                        _ => {}
                    }
                }
                if next_decision != row.decision
                    || next_color != row.color_label
                    || stars != row.rating
                {
                    updates.push(ImportedDecisionRow {
                        relative_path: row.relative_path,
                        decision: next_decision,
                        rating: stars,
                        color_label: next_color,
                        note: row.note,
                        keywords: row.keywords,
                        iptc: row.iptc,
                    });
                }
            }
        }
        "json" => {
            let path = json_path.ok_or_else(|| "請選擇要匯入的 Cadris JSON 檔案".to_string())?;
            let raw = read_bounded_regular_file(path, MAX_JSON_IMPORT_BYTES)
                .map_err(|error| format!("無法讀取 JSON 檔案：{error}"))?;
            let parsed: serde_json::Value =
                serde_json::from_str(&raw).map_err(|error| format!("JSON 格式無效：{error}"))?;
            if parsed.get("tool").and_then(|v| v.as_str()) == Some("Cadris Client Proofing Pack") {
                return Err("請使用交付選單的客戶回覆預覽，以保留自己的決定。".into());
            }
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
                    .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\r' | '\t'))
                    .take(MAX_NOTE_CHARS)
                    .collect();
                let keywords: Vec<String> = entry
                    .get("keywords")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| item.as_str())
                            .map(|s| {
                                s.trim()
                                    .chars()
                                    .filter(|ch| !ch.is_control())
                                    .take(128)
                                    .collect::<String>()
                            })
                            .filter(|s| !s.is_empty())
                            .take(64)
                            .collect()
                    })
                    .unwrap_or_else(|| existing.keywords.clone());
                let clean_iptc_field = |value: Option<String>| -> Option<String> {
                    value.and_then(|raw| {
                        let cleaned: String = raw
                            .trim()
                            .chars()
                            .filter(|ch| !ch.is_control())
                            .take(256)
                            .collect();
                        (!cleaned.is_empty()).then_some(cleaned)
                    })
                };
                let iptc: PhotoIptc = entry
                    .get("iptc")
                    .and_then(|v| serde_json::from_value::<PhotoIptc>(v.clone()).ok())
                    .map(|raw| PhotoIptc {
                        creator: clean_iptc_field(raw.creator),
                        copyright: clean_iptc_field(raw.copyright),
                        city: clean_iptc_field(raw.city),
                        country: clean_iptc_field(raw.country),
                    })
                    .unwrap_or_else(|| existing.iptc.clone());
                updates.push(ImportedDecisionRow {
                    relative_path: rel.to_string(),
                    decision,
                    rating,
                    color_label,
                    note,
                    keywords,
                    iptc,
                });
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
                    "INSERT INTO decisions(relative_path, decision, rating, color_label, note, keywords_json, iptc_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, unixepoch())
                     ON CONFLICT(relative_path) DO UPDATE SET
                        decision = excluded.decision,
                        rating = excluded.rating,
                        color_label = excluded.color_label,
                        note = excluded.note,
                        keywords_json = excluded.keywords_json,
                        iptc_json = excluded.iptc_json,
                        updated_at = unixepoch()",
                )
                .map_err(|error| format!("無法準備匯入寫入：{error}"))?;
            for row in updates {
                let kw_json = serde_json::to_string(&row.keywords).unwrap_or_else(|_| "[]".into());
                let iptc_json = serde_json::to_string(&row.iptc).unwrap_or_else(|_| "{}".into());
                stmt.execute(params![
                    row.relative_path,
                    row.decision,
                    row.rating,
                    row.color_label,
                    row.note,
                    kw_json,
                    iptc_json
                ])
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

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReplyValue {
    decision: String,
    rating: u8,
    note: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct FeedbackRow {
    path: String,
    item: String,
    decision: String,
    rating: u8,
    note: String,
    previous: Option<ReplyValue>,
    photographer: Option<ReplyValue>,
    changed: bool,
    batch: String,
}
#[derive(serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackPreview {
    rows: Vec<FeedbackRow>,
    unmatched: usize,
    duplicate: usize,
    legacy: bool,
    token: String,
    undo_batch: Option<String>,
    undo_count: i64,
}

pub fn client_feedback(
    conn: &mut Connection,
    raw: Option<&str>,
    confirm: Option<&str>,
) -> Result<Option<FeedbackPreview>, String> {
    use rusqlite::OptionalExtension;
    let mut result = FeedbackPreview::default();
    let value = |r: &rusqlite::Row<'_>| -> rusqlite::Result<ReplyValue> {
        Ok(ReplyValue {
            decision: r.get(0)?,
            rating: r.get(1)?,
            note: r.get(2)?,
        })
    };
    let Some(raw) = raw else {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        if let Some(batch) = confirm {
            let removed = tx
                .execute(
                    "DELETE FROM client_replies WHERE (pack,item) IN
                 (SELECT pack,item FROM client_reply_undo WHERE batch=?1)",
                    [batch],
                )
                .map_err(|e| e.to_string())?;
            if removed == 0 {
                return Err("回覆紀錄已更新，請重新檢視".into());
            }
            tx.execute_batch(
                "INSERT INTO client_replies SELECT pack,item,decision,rating,note
                FROM client_reply_undo WHERE decision IS NOT NULL;
                DELETE FROM client_reply_undo;",
            )
            .map_err(|e| e.to_string())?;
        }
        (result.undo_batch, result.undo_count) = tx
            .query_row(
                "SELECT MAX(batch),COUNT(*) FROM client_reply_undo",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        let conn = &tx;
        let mut stmt=conn.prepare("SELECT p.relative_path,r.item,r.decision,r.rating,r.note,r.pack,d.decision,d.rating,d.note FROM client_replies r
        JOIN proof_items i USING(pack,item) JOIN portable_photos p ON i.photo_id=p.photo_id AND i.digest=p.digest
        JOIN library_photos l ON l.relative_path=p.relative_path LEFT JOIN decisions d ON d.relative_path=p.relative_path ORDER BY r.rowid DESC").map_err(|e|e.to_string())?;
        result.rows = stmt
            .query_map([], |r| {
                Ok(FeedbackRow {
                    path: r.get(0)?,
                    item: r.get(1)?,
                    decision: r.get(2)?,
                    rating: r.get(3)?,
                    note: r.get(4)?,
                    batch: r.get(5)?,
                    previous: None,
                    changed: false,
                    photographer: match r.get::<_, Option<String>>(6)? {
                        Some(decision) => Some(ReplyValue {
                            decision,
                            rating: r.get(7)?,
                            note: r.get(8)?,
                        }),
                        None => None,
                    },
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())?;
        drop(stmt);
        tx.commit().map_err(|e| e.to_string())?;
        return Ok(Some(result));
    };
    let json: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if json["tool"] != "Cadris Client Proofing Pack" {
        if confirm.is_some() {
            return Err("回覆內容已變更".into());
        }
        return Ok(None);
    }
    let entries = json["decisions"].as_array().ok_or("缺少客戶回覆清單")?;
    if entries.len() > 2000 {
        return Err("客戶回覆超出 2000 筆上限".into());
    }
    let mut token = blake3::Hasher::new();
    token.update(raw.as_bytes());
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let legacy_key = format!("legacy-{}", blake3::hash(raw.as_bytes()).to_hex());
    result.legacy = json.get("packId").is_none();
    let pack = if result.legacy {
        legacy_key.as_str()
    } else {
        json["packId"]
            .as_str()
            .filter(|id| id.len() == 32 && id.bytes().all(|v| v.is_ascii_hexdigit()))
            .ok_or("挑片包識別碼無效")?
    };
    if !result.legacy
        && !tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM proof_items WHERE pack=?1)",
                [pack],
                |r| r.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())?
    {
        return Err("這份回覆不屬於目前圖庫的挑片包，請開啟原圖庫".into());
    }
    let mut undo: Option<String> = None;
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let Some(item) = entry["relativePath"].as_str() else {
            result.unmatched += 1;
            continue;
        };
        if !seen.insert(item) {
            result.duplicate += 1;
            continue;
        }
        let sql = if result.legacy {
            "SELECT p.relative_path,p.photo_id,p.digest FROM portable_photos p JOIN library_photos USING(relative_path)
       WHERE p.relative_path=?2 AND p.digest IS NOT NULL AND ?1 IS NOT NULL"
        } else {
            "SELECT p.relative_path,p.photo_id,p.digest FROM proof_items i JOIN portable_photos p ON p.photo_id=i.photo_id AND p.digest=i.digest
       JOIN library_photos l ON p.relative_path=l.relative_path WHERE i.pack=?1 AND i.item=?2"
        };
        let matched: Option<(String, String, String)> = tx
            .query_row(sql, [pack, item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((path, id, digest)) = matched else {
            result.unmatched += 1;
            continue;
        };
        let decision = entry["decision"]
            .as_str()
            .filter(|d| matches!(*d, "keep" | "unreviewed" | "reject"))
            .ok_or("回覆旗標無效")?;
        let rating = entry["rating"]
            .as_u64()
            .filter(|r| *r <= 5)
            .ok_or("回覆星等無效")? as u8;
        let note: String = entry["note"]
            .as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .take(MAX_NOTE_CHARS)
            .collect();
        token.update(id.as_bytes());
        token.update(digest.as_bytes());
        token.update(path.as_bytes());
        let previous = tx
            .query_row(
                "SELECT decision,rating,note FROM client_replies WHERE pack=?1 AND item=?2",
                [pack, item],
                value,
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let photographer = tx
            .query_row(
                "SELECT decision,rating,note FROM decisions WHERE relative_path=?1",
                [&path],
                value,
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let changed = previous
            .as_ref()
            .is_none_or(|v| v.decision != decision || v.rating != rating || v.note != note);
        token.update(&serde_json::to_vec(&previous).map_err(|e| e.to_string())?);
        if confirm.is_some() && changed {
            if undo.is_none() {
                tx.execute("DELETE FROM client_reply_undo", [])
                    .map_err(|e| e.to_string())?;
                undo = Some(
                    tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
                        .map_err(|e| e.to_string())?,
                );
            }
            tx.execute(
                "INSERT INTO client_reply_undo SELECT ?1,?2,?3,r.decision,r.rating,r.note
              FROM (SELECT 1) LEFT JOIN client_replies r ON r.pack=?2 AND r.item=?3",
                params![undo, pack, item],
            )
            .map_err(|e| e.to_string())?;
            if result.legacy {
                tx.execute(
                    "INSERT OR IGNORE INTO proof_items VALUES(?1,?2,?3,?4)",
                    [pack, item, &id, &digest],
                )
                .map_err(|e| e.to_string())?;
            }
            tx.execute("INSERT INTO client_replies VALUES(?1,?2,?3,?4,?5)
          ON CONFLICT(pack,item) DO UPDATE SET decision=excluded.decision,rating=excluded.rating,note=excluded.note",
          params![pack,item,decision,rating,note]).map_err(|e|e.to_string())?;
        }
        result.rows.push(FeedbackRow {
            path,
            item: item.into(),
            decision: decision.into(),
            rating,
            note,
            previous,
            photographer,
            changed,
            batch: pack.to_string(),
        });
    }
    result.token = token.finalize().to_hex().to_string();
    if confirm.is_some_and(|c| c != result.token) {
        return Err("回覆或圖庫已變更，請重新預覽".into());
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Some(result))
}

pub fn read_reply_file(path: &Path) -> Result<String, String> {
    read_bounded_regular_file(path, MAX_JSON_IMPORT_BYTES)
}

#[cfg(test)]
mod delivery_tests {
    use super::*;
    #[test]
    fn customer_reply_is_idempotent_bound_to_pack_and_independent_of_decisions() {
        let tmp = tempfile::tempdir().unwrap();
        let mut db = crate::core::db::open_manifest(tmp.path()).unwrap();
        db.execute_batch("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at)
      VALUES('a.jpg','a','jpg',3,1,1);
      INSERT INTO portable_photos VALUES('a.jpg','id','digest');
      INSERT INTO decisions(relative_path,decision,rating,note,updated_at) VALUES('a.jpg','keep',4,'mine',1);
      INSERT INTO proof_items VALUES('0123456789abcdef0123456789abcdef','1','id','digest');").unwrap();
        let raw = r#"{"tool":"Cadris Client Proofing Pack","packId":"0123456789abcdef0123456789abcdef","decisions":[{"relativePath":"1","decision":"keep","rating":5,"note":"client"},{"relativePath":"1"},{"relativePath":"2"}]}"#;
        let preview = client_feedback(&mut db, Some(raw), None).unwrap().unwrap();
        assert_eq!(
            (preview.rows.len(), preview.duplicate, preview.unmatched),
            (1, 1, 1)
        );
        assert!(client_feedback(
            &mut db,
            Some(&raw.replace("client", "later")),
            Some(&preview.token)
        )
        .is_err());
        assert!(client_feedback(&mut db, None, None)
            .unwrap()
            .unwrap()
            .rows
            .is_empty());
        client_feedback(&mut db, Some(raw), Some(&preview.token)).unwrap();
        let again = client_feedback(&mut db, Some(raw), None).unwrap().unwrap();
        assert!(!again.rows[0].changed);
        client_feedback(&mut db, Some(raw), Some(&again.token)).unwrap();
        let first = client_feedback(&mut db, None, None).unwrap().unwrap();
        assert_eq!(first.rows[0].photographer.as_ref().unwrap().rating, 4);
        let updated = raw.replace("client", "later");
        let delta = client_feedback(&mut db, Some(&updated), None)
            .unwrap()
            .unwrap();
        assert_eq!(delta.rows[0].previous.as_ref().unwrap().note, "client");
        client_feedback(&mut db, Some(&updated), Some(&delta.token)).unwrap();
        assert!(client_feedback(&mut db, None, first.undo_batch.as_deref()).is_err());
        let latest = client_feedback(&mut db, None, None).unwrap().unwrap();
        assert_eq!(latest.rows[0].note, "later");
        client_feedback(&mut db, None, latest.undo_batch.as_deref()).unwrap();
        let saved = client_feedback(&mut db, None, None).unwrap().unwrap();
        assert_eq!(saved.rows.len(), 1);
        assert_eq!(saved.rows[0].note, "client");
        assert_eq!(saved.rows[0].rating, 5);
        let ours: (u8, String) = db
            .query_row("SELECT rating,note FROM decisions", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(ours, (4, "mine".into()));
        assert!(client_feedback(&mut db, Some(&raw.replace("abcdef", "123456")), None).is_err());
        let legacy = r#"{"tool":"Cadris Client Proofing Pack","decisions":[{"relativePath":"a.jpg","decision":"keep","rating":3}]}"#;
        assert!(
            client_feedback(&mut db, Some(legacy), None)
                .unwrap()
                .unwrap()
                .legacy
        );
    }
    #[test]
    fn targeted_xmp_reads_only_the_shared_stem() {
        let tmp = tempfile::tempdir().unwrap();
        let db = crate::core::db::open_manifest(tmp.path()).unwrap();
        for name in [
            "相片/a.1.JPG",
            "相片/a.1.RAW",
            "相片/a.1.copy.jpg",
            "相片/a.12.jpg",
            "a.1.jpg",
        ] {
            db.execute("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at)
            VALUES(?1,'a','jpg',3,1,1)",[name]).unwrap();
        }
        let rows = read_xmp_rows(&db, Some(&["相片/a.1.JPG".into()]), false).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].relative_path, "相片/a.1.RAW");
    }
    #[test]
    fn sidecar_pair_retains_complementary_fields_and_blocks_conflicting_notes() {
        let mut files = BTreeMap::new();
        let path = PathBuf::from("a.xmp");
        let first = XmpPayload {
            rating: 5,
            decision: "keep".into(),
            color_label: "none".into(),
            keywords: vec!["A".into()],
            ..Default::default()
        };
        let second = XmpPayload {
            rating: 0,
            decision: "unreviewed".into(),
            note: "cover".into(),
            color_label: "blue".into(),
            keywords: vec!["B".into()],
            ..Default::default()
        };
        merge_pair(&mut files, path.clone(), first).unwrap();
        merge_pair(&mut files, path.clone(), second.clone()).unwrap();
        assert_eq!(files[&path].color_label, "blue");
        assert_eq!(files[&path].note, "cover");
        assert_eq!(files[&path].keywords, ["A", "B"]);
        assert!(merge_pair(
            &mut files,
            path,
            XmpPayload {
                note: "different".into(),
                ..second
            }
        )
        .is_err());
    }
}
