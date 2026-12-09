use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const MAX_ICC_SCAN_BYTES: usize = 512 * 1024;
const MAX_ICC_PROFILE_BYTES: usize = 4 * 1024 * 1024;

/// Parse human-readable profile description (`desc` or ICC v4 `mluc`) from raw ICC bytes.
pub fn parse_icc_description(icc: &[u8]) -> Option<String> {
    if icc.len() < 132 || &icc[36..40] != b"acsp" {
        return None;
    }
    let tag_count = u32::from_be_bytes([icc[128], icc[129], icc[130], icc[131]]).min(256) as usize;
    for index in 0..tag_count {
        let entry_offset = 132 + index * 12;
        if entry_offset + 12 > icc.len() {
            break;
        }
        if &icc[entry_offset..entry_offset + 4] != b"desc" {
            continue;
        }
        let data_offset = u32::from_be_bytes([
            icc[entry_offset + 4],
            icc[entry_offset + 5],
            icc[entry_offset + 6],
            icc[entry_offset + 7],
        ]) as usize;
        let data_size = u32::from_be_bytes([
            icc[entry_offset + 8],
            icc[entry_offset + 9],
            icc[entry_offset + 10],
            icc[entry_offset + 11],
        ]) as usize;
        let data_end = data_offset.checked_add(data_size)?;
        if data_size < 12 || data_end > icc.len() {
            return None;
        }
        let slice = &icc[data_offset..data_end];
        if &slice[0..4] == b"desc" {
            let ascii_len = u32::from_be_bytes([slice[8], slice[9], slice[10], slice[11]]) as usize;
            let end = 12_usize.checked_add(ascii_len)?.min(slice.len());
            if end > 12 {
                let text = String::from_utf8_lossy(&slice[12..end])
                    .trim_matches('\0')
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        } else if &slice[0..4] == b"mluc" && slice.len() >= 28 {
            let record_count = u32::from_be_bytes([slice[8], slice[9], slice[10], slice[11]]);
            if record_count >= 1 {
                let str_len =
                    u32::from_be_bytes([slice[20], slice[21], slice[22], slice[23]]) as usize;
                let str_off =
                    u32::from_be_bytes([slice[24], slice[25], slice[26], slice[27]]) as usize;
                let str_end = str_off.checked_add(str_len)?;
                if str_end <= slice.len() && str_len >= 2 {
                    let units: Vec<u16> = slice[str_off..str_end]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_be_bytes(*pair))
                        .collect();
                    let text = String::from_utf16_lossy(&units)
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !text.is_empty() {
                        return Some(text);
                    }
                }
            }
        }
    }
    None
}

/// Normalize raw ICC profile description into a concise canonical photographer color space name.
pub fn normalize_color_space_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("display p3")
        || lower.contains("dci-p3")
        || lower.contains("dci p3")
        || (lower.contains("p3")
            && (lower.contains("display") || lower.contains("apple") || lower.contains("d65")))
    {
        return Some("Display P3".into());
    }
    if lower.contains("adobe rgb") || lower.contains("adobergb") {
        return Some("Adobe RGB".into());
    }
    if lower.contains("prophoto") || lower.contains("romm rgb") {
        return Some("ProPhoto RGB".into());
    }
    if lower.contains("rec. 2020")
        || lower.contains("rec2020")
        || lower.contains("bt.2020")
        || lower.contains("bt2020")
        || lower.contains("itu-r bt.2020")
    {
        return Some("Rec. 2020".into());
    }
    if lower.contains("srgb") || lower.contains("iec61966") {
        return Some("sRGB".into());
    }
    let clean: String = trimmed
        .chars()
        .filter(|ch| !ch.is_control())
        .take(48)
        .collect();
    (!clean.is_empty()).then_some(clean)
}

/// Extract concatenated ICC profile chunks from JPEG APP2 (`ICC_PROFILE\0`) segments.
pub fn extract_jpeg_icc_profile(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut pos = 2_usize;
    let mut expected_total: Option<usize> = None;
    let mut chunks: Vec<(u8, &[u8])> = Vec::new();
    let mut total_bytes = 0_usize;

    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            break;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        // Stop at Start Of Scan or End Of Image
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        // Standalone markers without length
        if matches!(marker, 0x01 | 0xD0..=0xD8) {
            continue;
        }
        if pos + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            break;
        }
        let payload = &bytes[pos + 2..pos + seg_len];
        if marker == 0xE2 && payload.len() > 14 && &payload[..12] == b"ICC_PROFILE\0" {
            let seq_no = payload[12];
            let seq_total = payload[13];
            if seq_no >= 1 && seq_total >= 1 && seq_no <= seq_total {
                expected_total = Some(seq_total as usize);
                let chunk = &payload[14..];
                total_bytes = total_bytes.saturating_add(chunk.len());
                if total_bytes > MAX_ICC_PROFILE_BYTES {
                    return None;
                }
                chunks.push((seq_no, chunk));
            }
        }
        pos += seg_len;
    }

    let total = expected_total?;
    if chunks.len() < total {
        return None;
    }
    chunks.sort_by_key(|(seq, _)| *seq);
    chunks.dedup_by_key(|(seq, _)| *seq);
    if chunks.len() != total {
        return None;
    }
    let mut icc = Vec::with_capacity(total_bytes);
    for (_, chunk) in chunks {
        icc.extend_from_slice(chunk);
    }
    (!icc.is_empty()).then_some(icc)
}

/// Fast header-only detection of PNG `iCCP` profile name or `sRGB` chunk (zero decompression).
fn detect_png_color_space(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8_usize;
    let mut saw_srgb = false;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let chunk_type = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            break;
        };
        if chunk_type == b"IDAT" || chunk_type == b"IEND" {
            break;
        }
        if chunk_type == b"iCCP" && data_start < bytes.len() {
            let end = data_end.min(bytes.len());
            if let Some(nul_pos) = bytes[data_start..end].iter().position(|byte| *byte == 0) {
                let name = String::from_utf8_lossy(&bytes[data_start..data_start + nul_pos]);
                if let Some(normalized) = normalize_color_space_name(&name) {
                    return Some(normalized);
                }
            }
        } else if chunk_type == b"sRGB" {
            saw_srgb = true;
        }
        let Some(next) = data_end.checked_add(4) else {
            break;
        };
        if next <= pos || next > bytes.len() {
            break;
        }
        pos = next;
    }
    saw_srgb.then(|| "sRGB".into())
}

/// Detect color space from EXIF ColorSpace / InteroperabilityIndex tags.
pub fn detect_exif_color_space(exif: &exif::Exif) -> Option<String> {
    let cs = exif
        .get_field(exif::Tag::ColorSpace, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0));
    match cs {
        Some(1) => Some("sRGB".into()),
        Some(2) => Some("Adobe RGB".into()),
        Some(0xFFFF) => {
            let interop = exif
                .get_field(exif::Tag::InteroperabilityIndex, exif::In::PRIMARY)
                .map(|field| field.display_value().to_string());
            if interop
                .as_deref()
                .is_some_and(|value| value.contains("R03"))
            {
                Some("Adobe RGB".into())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Fast color space detection using already-read file header bytes + parsed EXIF.
pub fn detect_color_space_from_head(head: &[u8], exif: Option<&exif::Exif>) -> Option<String> {
    if let Some(icc) = extract_jpeg_icc_profile(head) {
        if let Some(name) =
            parse_icc_description(&icc).and_then(|desc| normalize_color_space_name(&desc))
        {
            return Some(name);
        }
    }
    if let Some(png_space) = detect_png_color_space(head) {
        return Some(png_space);
    }
    exif.and_then(detect_exif_color_space)
}

/// Extract raw ICC profile bytes from a file on disk (used when platform decoders such as Windows WIC
/// do not return embedded ICC bytes directly).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn extract_file_icc_profile(path: &Path) -> Option<Vec<u8>> {
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len() as usize;
    let read_len = size.min(MAX_ICC_SCAN_BYTES);
    let mut buf = vec![0_u8; read_len];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut buf).ok()?;
    extract_jpeg_icc_profile(&buf)
}
