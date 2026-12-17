use std::{
    collections::HashSet,
    fs,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

const MAX_EMBEDDED_JPEG_BYTES: usize = 32 * 1024 * 1024;
const MAX_BOUNDED_EXIF_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ORIENTATION_FALLBACK_BYTES: u64 = 512 * 1024;
const MAX_CR3_EXIF_BOX_BYTES: usize = 256 * 1024;
pub(super) const RAW_EXTENSIONS: &[&str] =
    &["dng", "raf", "cr3", "cr2", "nef", "arw", "orf", "rw2"];

const CANON_CR3_META_UUID: [u8; 16] = [
    0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x66, 0x36,
];
const CANON_CR3_PRVW_UUID: [u8; 16] = [
    0xEA, 0xF4, 0x2B, 0x5E, 0x1C, 0x98, 0x4B, 0x88, 0xB9, 0xFB, 0xB7, 0xDC, 0x40, 0x6E, 0x4D, 0x16,
];

fn read_u16_endian(bytes: &[u8], little_endian: bool) -> u16 {
    if little_endian {
        u16::from_le_bytes([bytes[0], bytes[1]])
    } else {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }
}

fn read_u32_endian(bytes: &[u8], little_endian: bool) -> u32 {
    if little_endian {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    } else {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }
}

fn read_tiff_u32_value(
    file: &mut fs::File,
    field_type: u16,
    count: u32,
    value_bytes: &[u8; 4],
    little_endian: bool,
) -> Option<u32> {
    if count == 0 {
        return None;
    }
    match field_type {
        3 => {
            if count == 1 {
                Some(read_u16_endian(&value_bytes[0..2], little_endian) as u32)
            } else {
                let offset = read_u32_endian(value_bytes, little_endian) as u64;
                file.seek(SeekFrom::Start(offset)).ok()?;
                let mut buf = [0u8; 2];
                file.read_exact(&mut buf).ok()?;
                Some(read_u16_endian(&buf, little_endian) as u32)
            }
        }
        4 => {
            if count == 1 {
                Some(read_u32_endian(value_bytes, little_endian))
            } else {
                let offset = read_u32_endian(value_bytes, little_endian) as u64;
                file.seek(SeekFrom::Start(offset)).ok()?;
                let mut buf = [0u8; 4];
                file.read_exact(&mut buf).ok()?;
                Some(read_u32_endian(&buf, little_endian))
            }
        }
        _ => None,
    }
}

fn read_tiff_u32_values(
    file: &mut fs::File,
    field_type: u16,
    count: u32,
    value_bytes: &[u8; 4],
    little_endian: bool,
) -> Vec<u32> {
    if !matches!(field_type, 4 | 13) || count == 0 || count > 16 {
        return Vec::new();
    }
    if count == 1 {
        return vec![read_u32_endian(value_bytes, little_endian)];
    }
    let offset = read_u32_endian(value_bytes, little_endian) as u64;
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return Vec::new();
    }
    let mut buf = vec![0u8; (count as usize) * 4];
    if file.read_exact(&mut buf).is_err() {
        return Vec::new();
    }
    buf.as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| read_u32_endian(chunk, little_endian))
        .collect()
}

fn collect_tiff_jpeg_ranges(file: &mut fs::File, file_len: u64) -> Vec<(u64, usize)> {
    let mut header = [0u8; 8];
    if file.seek(SeekFrom::Start(0)).is_err() || file.read_exact(&mut header).is_err() {
        return Vec::new();
    }
    let little_endian = match &header[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return Vec::new(),
    };
    let magic = read_u16_endian(&header[2..4], little_endian);
    if !matches!(magic, 42 | 0x0055 | 0x4F52 | 0x5352) {
        return Vec::new();
    }
    let first_ifd = read_u32_endian(&header[4..8], little_endian) as u64;
    let mut pending = vec![first_ifd];
    let mut visited = HashSet::new();
    let mut ranges = Vec::new();

    while let Some(ifd_offset) = pending.pop() {
        if ifd_offset == 0 || ifd_offset >= file_len || !visited.insert(ifd_offset) {
            continue;
        }
        if visited.len() > 24 {
            break;
        }
        if file.seek(SeekFrom::Start(ifd_offset)).is_err() {
            continue;
        }
        let mut count_buf = [0u8; 2];
        if file.read_exact(&mut count_buf).is_err() {
            continue;
        }
        let raw_entry_count = read_u16_endian(&count_buf, little_endian) as usize;
        let entry_count = raw_entry_count.min(256);
        let mut entries_buf = vec![0u8; entry_count * 12];
        if file.read_exact(&mut entries_buf).is_err() {
            continue;
        }
        let next_ifd_offset = ifd_offset
            .saturating_add(2)
            .saturating_add((raw_entry_count as u64).saturating_mul(12));
        let mut next_buf = [0u8; 4];
        if next_ifd_offset + 4 <= file_len
            && file.seek(SeekFrom::Start(next_ifd_offset)).is_ok()
            && file.read_exact(&mut next_buf).is_ok()
        {
            let next_ifd = read_u32_endian(&next_buf, little_endian) as u64;
            if next_ifd > 0 && next_ifd < file_len {
                pending.push(next_ifd);
            }
        }

        let mut jpeg_offset: Option<u64> = None;
        let mut jpeg_length: Option<usize> = None;
        let mut strip_offset: Option<u64> = None;
        let mut strip_length: Option<usize> = None;

        for entry in entries_buf.as_chunks::<12>().0 {
            let tag = read_u16_endian(&entry[0..2], little_endian);
            let field_type = read_u16_endian(&entry[2..4], little_endian);
            let count = read_u32_endian(&entry[4..8], little_endian);
            let value_bytes: [u8; 4] = [entry[8], entry[9], entry[10], entry[11]];

            match tag {
                0x0201 => {
                    jpeg_offset =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(u64::from);
                }
                0x0202 => {
                    jpeg_length =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(|value| value as usize);
                }
                0x0111 if count == 1 => {
                    strip_offset =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(u64::from);
                }
                0x0117 if count == 1 => {
                    strip_length =
                        read_tiff_u32_value(file, field_type, count, &value_bytes, little_endian)
                            .map(|value| value as usize);
                }
                0x014A => {
                    for sub_ifd in
                        read_tiff_u32_values(file, field_type, count, &value_bytes, little_endian)
                    {
                        pending.push(u64::from(sub_ifd));
                    }
                }
                _ => {}
            }
        }

        for (offset, length) in [(jpeg_offset, jpeg_length), (strip_offset, strip_length)] {
            if let (Some(offset), Some(length)) = (offset, length) {
                if (1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&length)
                    && offset
                        .checked_add(length as u64)
                        .is_some_and(|end| end <= file_len)
                {
                    ranges.push((offset, length));
                }
            }
        }
    }
    ranges
}

fn read_raf_jpeg_range(file: &mut fs::File, file_len: u64) -> Option<(u64, usize)> {
    let mut header = [0u8; 92];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut header).ok()?;
    if &header[0..16] != b"FUJIFILMCCD-RAW " {
        return None;
    }
    let offset = u32::from_be_bytes([header[84], header[85], header[86], header[87]]) as u64;
    let length = u32::from_be_bytes([header[88], header[89], header[90], header[91]]) as usize;
    if !(1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&length) {
        return None;
    }
    offset
        .checked_add(length as u64)
        .filter(|end| *end <= file_len)?;
    Some((offset, length))
}

fn read_tiff_orientation_at(
    file: &mut fs::File,
    base_offset: u64,
    limit: u64,
) -> Option<image::metadata::Orientation> {
    if base_offset.checked_add(8)? > limit {
        return None;
    }
    file.seek(SeekFrom::Start(base_offset)).ok()?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header).ok()?;
    let little_endian = match &header[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = read_u16_endian(&header[2..4], little_endian);
    if !matches!(magic, 42 | 0x0055 | 0x4F52 | 0x5352) {
        return None;
    }
    let first_ifd = base_offset.checked_add(read_u32_endian(&header[4..8], little_endian) as u64)?;
    if first_ifd == base_offset || first_ifd.checked_add(2)? > limit {
        return None;
    }
    file.seek(SeekFrom::Start(first_ifd)).ok()?;
    let mut count_buf = [0u8; 2];
    file.read_exact(&mut count_buf).ok()?;
    let entry_count = (read_u16_endian(&count_buf, little_endian) as usize).min(256);
    let entries_len = (entry_count as u64).checked_mul(12)?;
    if first_ifd.checked_add(2)?.checked_add(entries_len)? > limit {
        return None;
    }
    let mut entries_buf = vec![0u8; entry_count * 12];
    file.read_exact(&mut entries_buf).ok()?;
    for entry in entries_buf.as_chunks::<12>().0 {
        let tag = read_u16_endian(&entry[0..2], little_endian);
        if tag == 0x0112 {
            let field_type = read_u16_endian(&entry[2..4], little_endian);
            let count = read_u32_endian(&entry[4..8], little_endian);
            let value_bytes = [entry[8], entry[9], entry[10], entry[11]];
            if field_type == 3 && count == 1 {
                let code = read_u16_endian(&value_bytes[0..2], little_endian);
                return u8::try_from(code)
                    .ok()
                    .and_then(image::metadata::Orientation::from_exif);
            }
        }
    }
    None
}

fn find_cr3_box(
    file: &mut fs::File,
    start: u64,
    end: u64,
    target_box: &[u8; 4],
    depth: u8,
    budget: &mut usize,
) -> Option<(u64, u64)> {
    if depth > 6 {
        return None;
    }
    let mut pos = start;
    while pos < end && *budget > 0 {
        *budget -= 1;
        let (box_type, body_start, box_end) = read_isobmff_box_header(file, pos, end)?;
        if &box_type == target_box {
            return Some((body_start, box_end));
        }
        match &box_type {
            b"moov" | b"trak" | b"mdia" | b"minf" => {
                if let Some(found) =
                    find_cr3_box(file, body_start, box_end, target_box, depth + 1, budget)
                {
                    return Some(found);
                }
            }
            b"uuid"
                if box_end.saturating_sub(body_start) >= 16
                    && file.seek(SeekFrom::Start(body_start)).is_ok() =>
            {
                let mut uuid = [0u8; 16];
                if file.read_exact(&mut uuid).is_ok() && uuid == CANON_CR3_META_UUID {
                    if let Some(found) = find_cr3_box(
                        file,
                        body_start + 16,
                        box_end,
                        target_box,
                        depth + 1,
                        budget,
                    ) {
                        return Some(found);
                    }
                }
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    None
}

fn read_cr3_cmt1_range(file: &mut fs::File, file_len: u64) -> Option<(u64, u64)> {
    if file_len < 24 || file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    let mut head = [0u8; 24];
    file.read_exact(&mut head).ok()?;
    if &head[4..8] != b"ftyp" {
        return None;
    }
    let major = &head[8..12];
    let has_crx = major == b"crx " || head[16..24].windows(4).any(|brand| brand == b"crx ");
    if !has_crx {
        return None;
    }
    let mut budget = 256_usize;
    find_cr3_box(file, 0, file_len, b"CMT1", 0, &mut budget)
}

pub(crate) fn read_raw_exif_orientation(photo_path: &Path) -> Option<image::metadata::Orientation> {
    let mut file = fs::File::open(photo_path).ok()?;
    let file_len = file.metadata().ok()?.len();

    // 1. Fujifilm RAF: parse EXIF orientation from the embedded JPEG header (bounded 64 KiB).
    if let Some((offset, length)) = read_raf_jpeg_range(&mut file, file_len) {
        if file.seek(SeekFrom::Start(offset)).is_ok() {
            let mut probe = vec![0u8; length.min(64 * 1024)];
            if file.read_exact(&mut probe).is_ok() {
                if let Ok(exif) =
                    exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&probe))
                {
                    if let Some(value) = exif
                        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                        .and_then(|field| field.value.get_uint(0))
                    {
                        return image::metadata::Orientation::from_exif(value as u8);
                    }
                }
            }
        }
    }

    // 2. Canon CR3: read orientation directly from the small CMT1 TIFF IFD0 box.
    if let Some((cmt_start, cmt_end)) = read_cr3_cmt1_range(&mut file, file_len) {
        if let Some(orientation) = read_tiff_orientation_at(&mut file, cmt_start, cmt_end) {
            return Some(orientation);
        }
    }

    // 3. TIFF-based RAWs (DNG/NEF/ARW/CR2/ORF/RW2): seek directly to IFD0 (~3 KiB read,
    //    never slurping a 40–120 MB RAW file into RAM via kamadak-exif).
    if let Some(orientation) = read_tiff_orientation_at(&mut file, 0, file_len) {
        return Some(orientation);
    }

    // 4. Non-TIFF fallback (e.g. HEIC/JPEG): strictly bounded container read.
    if file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    let exif = exif::Reader::new()
        .read_from_container(&mut BufReader::with_capacity(
            64 * 1024,
            file.take(MAX_ORIENTATION_FALLBACK_BYTES),
        ))
        .ok()?;
    let value = exif
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
        .value
        .get_uint(0)?;
    image::metadata::Orientation::from_exif(value as u8)
}

/// Reads EXIF metadata with strict memory bounds (<= 2 MiB), including Fujifilm RAF and Canon CR3
/// containers that `kamadak-exif` cannot parse directly, and never slurping entire TIFF RAW files.
pub(crate) fn read_bounded_exif(
    file: &mut fs::File,
    head: &[u8],
    file_size: u64,
) -> Option<exif::Exif> {
    if let Ok(parsed) = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(head)) {
        return Some(parsed);
    }

    // Fujifilm RAF: EXIF lives inside the embedded JPEG preview.
    if head.len() >= 16 && &head[0..16] == b"FUJIFILMCCD-RAW " {
        if let Some((offset, length)) = read_raf_jpeg_range(file, file_size) {
            if file.seek(SeekFrom::Start(offset)).is_ok() {
                let mut probe = vec![0u8; length.min(256 * 1024)];
                if file.read_exact(&mut probe).is_ok() {
                    if let Ok(parsed) =
                        exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&probe))
                    {
                        return Some(parsed);
                    }
                }
            }
        }
        return None;
    }

    // Canon CR3: primary EXIF TIFF block lives in `moov -> uuid(CANON_CR3_META_UUID) -> CMT1`.
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        if let Some((cmt_start, cmt_end)) = read_cr3_cmt1_range(file, file_size) {
            let box_len = cmt_end.saturating_sub(cmt_start) as usize;
            if (8..=MAX_CR3_EXIF_BOX_BYTES).contains(&box_len)
                && file.seek(SeekFrom::Start(cmt_start)).is_ok()
            {
                let mut tiff_bytes = vec![0u8; box_len];
                if file.read_exact(&mut tiff_bytes).is_ok() {
                    if let Ok(parsed) = exif::Reader::new()
                        .read_from_container(&mut std::io::Cursor::new(&tiff_bytes))
                    {
                        return Some(parsed);
                    }
                }
            }
        }
    }

    if file_size <= head.len() as u64 || file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    exif::Reader::new()
        .read_from_container(&mut BufReader::with_capacity(
            64 * 1024,
            file.take(MAX_BOUNDED_EXIF_BYTES),
        ))
        .ok()
}

fn read_isobmff_box_header(
    file: &mut fs::File,
    pos: u64,
    limit: u64,
) -> Option<([u8; 4], u64, u64)> {
    if pos.checked_add(8)? > limit {
        return None;
    }
    file.seek(SeekFrom::Start(pos)).ok()?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header).ok()?;
    let size32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
    let box_type = [header[4], header[5], header[6], header[7]];
    let (total_size, header_len) = match size32 {
        0 => (limit.checked_sub(pos)?, 8_u64),
        1 => {
            if pos.checked_add(16)? > limit {
                return None;
            }
            let mut ext = [0u8; 8];
            file.read_exact(&mut ext).ok()?;
            (u64::from_be_bytes(ext), 16_u64)
        }
        other => (other, 8_u64),
    };
    if total_size < header_len {
        return None;
    }
    let end = pos.checked_add(total_size)?.min(limit);
    Some((box_type, pos + header_len, end))
}

fn scan_cr3_prvw_box(
    file: &mut fs::File,
    payload_start: u64,
    payload_end: u64,
    ranges: &mut Vec<(u64, usize)>,
) {
    let payload_len = payload_end.saturating_sub(payload_start);
    if payload_len < 32 {
        return;
    }
    let probe_len = payload_len.min(64) as usize;
    if file.seek(SeekFrom::Start(payload_start)).is_err() {
        return;
    }
    let mut probe = vec![0u8; probe_len];
    if file.read_exact(&mut probe).is_err() {
        return;
    }
    if let Some(rel_soi) = probe
        .windows(3)
        .position(|window| window == [0xFF, 0xD8, 0xFF])
    {
        let jpeg_offset = payload_start + rel_soi as u64;
        let jpeg_len = payload_end.saturating_sub(jpeg_offset) as usize;
        if (1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&jpeg_len) {
            ranges.push((jpeg_offset, jpeg_len));
        }
    }
}

fn scan_cr3_stbl_box(
    file: &mut fs::File,
    start: u64,
    end: u64,
    file_len: u64,
    ranges: &mut Vec<(u64, usize)>,
) {
    let mut chunk_offset: Option<u64> = None;
    let mut sample_size: Option<usize> = None;
    let mut pos = start;
    let mut visited = 0_usize;
    while pos < end && visited < 64 {
        visited += 1;
        let Some((box_type, body_start, box_end)) = read_isobmff_box_header(file, pos, end) else {
            break;
        };
        match &box_type {
            b"stco" if box_end.saturating_sub(body_start) >= 12 => {
                if file.seek(SeekFrom::Start(body_start)).is_ok() {
                    let mut buf = [0u8; 12];
                    if file.read_exact(&mut buf).is_ok() {
                        let count = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
                        if count >= 1 {
                            chunk_offset =
                                Some(u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]) as u64);
                        }
                    }
                }
            }
            b"co64" if box_end.saturating_sub(body_start) >= 16 => {
                if file.seek(SeekFrom::Start(body_start)).is_ok() {
                    let mut buf = [0u8; 16];
                    if file.read_exact(&mut buf).is_ok() {
                        let count = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
                        if count >= 1 {
                            chunk_offset = Some(u64::from_be_bytes([
                                buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14],
                                buf[15],
                            ]));
                        }
                    }
                }
            }
            b"stsz"
                if box_end.saturating_sub(body_start) >= 12
                    && file.seek(SeekFrom::Start(body_start)).is_ok() =>
            {
                let mut buf = [0u8; 16];
                let avail = (box_end - body_start).min(16) as usize;
                if file.read_exact(&mut buf[..avail]).is_ok() {
                    let fixed = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
                    if fixed > 0 {
                        sample_size = Some(fixed);
                    } else if avail >= 16 {
                        let count = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]);
                        if count >= 1 {
                            sample_size =
                                Some(u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]])
                                    as usize);
                        }
                    }
                }
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }

    if let (Some(offset), Some(length)) = (chunk_offset, sample_size) {
        if (1024..=MAX_EMBEDDED_JPEG_BYTES).contains(&length)
            && offset
                .checked_add(length as u64)
                .is_some_and(|tail| tail <= file_len)
        {
            ranges.push((offset, length));
        }
    }
}

fn scan_cr3_container(
    file: &mut fs::File,
    start: u64,
    end: u64,
    file_len: u64,
    depth: u8,
    budget: &mut usize,
    ranges: &mut Vec<(u64, usize)>,
) {
    if depth > 8 {
        return;
    }
    let mut pos = start;
    while pos < end && *budget > 0 {
        *budget -= 1;
        let Some((box_type, body_start, box_end)) = read_isobmff_box_header(file, pos, end) else {
            break;
        };
        match &box_type {
            b"PRVW" | b"THMB" => scan_cr3_prvw_box(file, body_start, box_end, ranges),
            b"stbl" => scan_cr3_stbl_box(file, body_start, box_end, file_len, ranges),
            b"moov" | b"trak" | b"mdia" | b"minf" => {
                scan_cr3_container(
                    file,
                    body_start,
                    box_end,
                    file_len,
                    depth + 1,
                    budget,
                    ranges,
                );
            }
            b"uuid"
                if box_end.saturating_sub(body_start) >= 16
                    && file.seek(SeekFrom::Start(body_start)).is_ok() =>
            {
                let mut uuid = [0u8; 16];
                if file.read_exact(&mut uuid).is_ok() {
                    if uuid == CANON_CR3_META_UUID {
                        scan_cr3_container(
                            file,
                            body_start + 16,
                            box_end,
                            file_len,
                            depth + 1,
                            budget,
                            ranges,
                        );
                    } else if uuid == CANON_CR3_PRVW_UUID {
                        scan_cr3_container(
                            file,
                            body_start + 16,
                            box_end,
                            file_len,
                            depth + 1,
                            budget,
                            ranges,
                        );
                        if box_end.saturating_sub(body_start + 24) >= 32 {
                            scan_cr3_container(
                                file,
                                body_start + 24,
                                box_end,
                                file_len,
                                depth + 1,
                                budget,
                                ranges,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
}

fn collect_cr3_jpeg_ranges(file: &mut fs::File, file_len: u64) -> Option<Vec<(u64, usize)>> {
    if file_len < 24 || file.seek(SeekFrom::Start(0)).is_err() {
        return None;
    }
    let mut head = [0u8; 24];
    file.read_exact(&mut head).ok()?;
    if &head[4..8] != b"ftyp" {
        return None;
    }
    let major = &head[8..12];
    let has_crx = major == b"crx " || head[16..24].windows(4).any(|brand| brand == b"crx ");
    if !has_crx {
        return None;
    }
    let mut ranges = Vec::new();
    let mut budget = 512_usize;
    scan_cr3_container(file, 0, file_len, file_len, 0, &mut budget, &mut ranges);
    Some(ranges)
}

pub fn extract_embedded_jpeg_preview(
    photo_path: &Path,
    min_longest_edge: u32,
    preferred_edge: Option<u32>,
) -> Option<Vec<u8>> {
    let mut file = fs::File::open(photo_path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let mut ranges = Vec::new();
    if let Some(range) = read_raf_jpeg_range(&mut file, file_len) {
        ranges.push(range);
    } else if let Some(cr3_ranges) = collect_cr3_jpeg_ranges(&mut file, file_len) {
        ranges = cr3_ranges;
    } else {
        ranges = collect_tiff_jpeg_ranges(&mut file, file_len);
    }
    if ranges.is_empty() {
        return None;
    }

    // Inspect only JPEG headers (dimensions) via bounded stream so we avoid reading
    // every multi-megabyte embedded preview into RAM before picking a single candidate.
    let mut candidates: Vec<(u32, u64, usize)> = Vec::new();
    for (offset, length) in ranges {
        if file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut magic = [0u8; 3];
        if file.read_exact(&mut magic).is_err() || magic != [0xFF, 0xD8, 0xFF] {
            continue;
        }
        if file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut limited = BufReader::new((&mut file).take(length as u64));
        let Ok((width, height)) =
            image::ImageReader::with_format(&mut limited, image::ImageFormat::Jpeg)
                .into_dimensions()
        else {
            continue;
        };
        let longest = width.max(height);
        if longest >= min_longest_edge {
            candidates.push((longest, offset, length));
        }
    }

    if candidates.is_empty() {
        return None;
    }

    // For thumbnails, prefer the smallest embedded JPEG that still meets the target edge
    // so we decode far fewer pixels; otherwise pick the largest available preview.
    let chosen = if let Some(target) = preferred_edge {
        candidates
            .iter()
            .copied()
            .filter(|(longest, _, _)| *longest >= target)
            .min_by_key(|(longest, _, _)| *longest)
    } else {
        None
    }
    .or_else(|| {
        candidates
            .into_iter()
            .max_by_key(|(longest, _, _)| *longest)
    })?;

    let (_, offset, length) = chosen;
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return None;
    }
    let mut bytes = vec![0u8; length];
    if file.read_exact(&mut bytes).is_err() {
        return None;
    }
    Some(bytes)
}
