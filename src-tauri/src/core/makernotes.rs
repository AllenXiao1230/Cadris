use crate::models::AfFocusPoint;

const MAX_IFD_ENTRIES: usize = 256;
const MAX_AF_POINTS: usize = 32;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MakerNoteInfo {
    pub af_points: Vec<AfFocusPoint>,
    pub focus_mode: Option<String>,
    pub shutter_count: Option<u32>,
    pub film_simulation: Option<String>,
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, bytes: &[u8]) -> Option<u16> {
        let arr: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(arr),
            Self::Big => u16::from_be_bytes(arr),
        })
    }

    fn i16(self, bytes: &[u8]) -> Option<i16> {
        let arr: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(match self {
            Self::Little => i16::from_le_bytes(arr),
            Self::Big => i16::from_be_bytes(arr),
        })
    }

    fn u32(self, bytes: &[u8]) -> Option<u32> {
        let arr: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(arr),
            Self::Big => u32::from_be_bytes(arr),
        })
    }
}

struct IfdEntry<'a> {
    tag: u16,
    field_type: u16,
    count: usize,
    raw: &'a [u8],
    endian: Endian,
}

impl<'a> IfdEntry<'a> {
    fn u16_at(&self, index: usize) -> Option<u16> {
        let start = index.checked_mul(2)?;
        self.endian.u16(self.raw.get(start..start + 2)?)
    }

    fn i16_at(&self, index: usize) -> Option<i16> {
        let start = index.checked_mul(2)?;
        self.endian.i16(self.raw.get(start..start + 2)?)
    }

    fn u32_value(&self) -> Option<u32> {
        match self.field_type {
            3 => self.u16_at(0).map(u32::from),
            4 => self.endian.u32(self.raw.get(..4)?),
            _ => None,
        }
    }

    fn ascii_string(&self) -> Option<String> {
        if self.field_type != 2 {
            return None;
        }
        let end = self
            .raw
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.raw.len());
        let text = std::str::from_utf8(&self.raw[..end]).ok()?.trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

fn type_unit_size(field_type: u16) -> Option<usize> {
    match field_type {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

fn parse_ifd<'a>(
    buffer: &'a [u8],
    base_offset: usize,
    ifd_offset: usize,
    endian: Endian,
) -> Vec<IfdEntry<'a>> {
    let Some(count_slice) = buffer.get(ifd_offset..ifd_offset.saturating_add(2)) else {
        return Vec::new();
    };
    let Some(raw_count) = endian.u16(count_slice) else {
        return Vec::new();
    };
    let count = usize::from(raw_count).min(MAX_IFD_ENTRIES);
    let mut entries = Vec::with_capacity(count);

    for i in 0..count {
        let Some(entry_pos) = ifd_offset
            .checked_add(2)
            .and_then(|v| v.checked_add(i.checked_mul(12)?))
        else {
            break;
        };
        let Some(entry_bytes) = buffer.get(entry_pos..entry_pos.saturating_add(12)) else {
            break;
        };
        let (Some(tag), Some(field_type), Some(val_count)) = (
            endian.u16(&entry_bytes[0..2]),
            endian.u16(&entry_bytes[2..4]),
            endian.u32(&entry_bytes[4..8]),
        ) else {
            continue;
        };
        let Some(unit_size) = type_unit_size(field_type) else {
            continue;
        };
        let val_count = val_count as usize;
        let Some(total_bytes) = val_count.checked_mul(unit_size) else {
            continue;
        };
        if total_bytes > 65_536 {
            continue;
        }
        let raw = if total_bytes <= 4 {
            &entry_bytes[8..8 + total_bytes]
        } else {
            let Some(rel_offset) = endian.u32(&entry_bytes[8..12]).map(|v| v as usize) else {
                continue;
            };
            let Some(start) = base_offset.checked_add(rel_offset) else {
                continue;
            };
            let Some(end) = start.checked_add(total_bytes) else {
                continue;
            };
            let Some(slice) = buffer.get(start..end) else {
                continue;
            };
            slice
        };
        entries.push(IfdEntry {
            tag,
            field_type,
            count: val_count,
            raw,
            endian,
        });
    }
    entries
}

/// Applies EXIF Orientation (`1..=8`) to a normalized AF focus box so portrait/rotated
/// photos display the AF box in the exact rendered coordinate space.
pub fn orient_af_point(point: AfFocusPoint, orientation: u16) -> AfFocusPoint {
    let x = point.x.clamp(0.0, 1.0);
    let y = point.y.clamp(0.0, 1.0);
    let w = point.width.clamp(0.01, 0.5);
    let h = point.height.clamp(0.01, 0.5);
    let (nx, ny, nw, nh) = match orientation {
        2 => (1.0 - x, y, w, h),
        3 => (1.0 - x, 1.0 - y, w, h),
        4 => (x, 1.0 - y, w, h),
        5 => (y, x, h, w),
        6 => (1.0 - y, x, h, w),
        7 => (1.0 - y, 1.0 - x, h, w),
        8 => (y, 1.0 - x, h, w),
        _ => (x, y, w, h),
    };
    AfFocusPoint {
        x: nx.clamp(0.0, 1.0),
        y: ny.clamp(0.0, 1.0),
        width: nw,
        height: nh,
        active: point.active,
    }
}

fn parse_fujifilm(note: &[u8], image_dims: Option<(u32, u32)>) -> MakerNoteInfo {
    let mut info = MakerNoteInfo::default();
    if note.len() < 14 || !note.starts_with(b"FUJIFILM") {
        return info;
    }
    let Some(ifd_offset) = Endian::Little.u32(&note[8..12]).map(|v| v as usize) else {
        return info;
    };
    let entries = parse_ifd(note, 0, ifd_offset, Endian::Little);
    let mut saturation_bw: Option<&'static str> = None;

    for entry in entries {
        match entry.tag {
            0x1022 => {
                if let Some(code) = entry.u16_at(0) {
                    info.focus_mode = Some(match code {
                        0 => "AF".into(),
                        1 => "MF".into(),
                        _ => "AF".into(),
                    });
                }
            }
            0x1023 => {
                if entry.count >= 2 {
                    if let (Some(px), Some(py), Some((iw, ih))) =
                        (entry.u16_at(0), entry.u16_at(1), image_dims)
                    {
                        if iw > 0 && ih > 0 && u32::from(px) <= iw && u32::from(py) <= ih {
                            info.af_points.push(AfFocusPoint {
                                x: f32::from(px) / iw as f32,
                                y: f32::from(py) / ih as f32,
                                width: 0.055,
                                height: 0.055,
                                active: true,
                            });
                        }
                    }
                }
            }
            0x1003 => {
                if let Some(code) = entry.u16_at(0) {
                    saturation_bw = match code {
                        0x300 => Some("Monochrome"),
                        0x301 => Some("Monochrome + R"),
                        0x302 => Some("Monochrome + Ye"),
                        0x303 => Some("Monochrome + G"),
                        0x500 => Some("Acros"),
                        0x501 => Some("Acros + R"),
                        0x502 => Some("Acros + Ye"),
                        0x503 => Some("Acros + G"),
                        _ => None,
                    };
                }
            }
            0x1401 => {
                if let Some(code) = entry.u16_at(0) {
                    let mode = match code {
                        0x000 => Some("Provia / Standard"),
                        0x100 => Some("Studio Portrait"),
                        0x110 => Some("Studio Portrait Enhanced"),
                        0x120 | 0x200 => Some("Astia / Soft"),
                        0x300 => Some("Studio Portrait Ex"),
                        0x400 => Some("Velvia / Vivid"),
                        0x500 => Some("PRO Neg. Std"),
                        0x501 => Some("PRO Neg. Hi"),
                        0x600 => Some("Classic Chrome"),
                        0x700 => Some("ETERNA / Cinema"),
                        0x800 => Some("Classic Neg."),
                        0x900 => Some("ETERNA Bleach Bypass"),
                        0xA00 => Some("Nostalgic Neg."),
                        0xB00 => Some("REALA ACE"),
                        _ => None,
                    };
                    if let Some(label) = mode {
                        info.film_simulation = Some(label.into());
                    }
                }
            }
            0x1438 => {
                if let Some(count) = entry.u32_value() {
                    if count > 0 {
                        info.shutter_count = Some(count);
                    }
                }
            }
            _ => {}
        }
    }
    if info.film_simulation.is_none() {
        if let Some(bw) = saturation_bw {
            info.film_simulation = Some(bw.into());
        }
    }
    info
}

fn parse_sony(note: &[u8]) -> MakerNoteInfo {
    let mut info = MakerNoteInfo::default();
    let ifd_offset = if note.starts_with(b"SONY DSC \0\0\0") {
        12
    } else {
        0
    };
    let entries = parse_ifd(note, 0, ifd_offset, Endian::Little);
    for entry in entries {
        match entry.tag {
            0x201B | 0xB042 => {
                if info.focus_mode.is_none() {
                    if let Some(code) = entry.u16_at(0) {
                        info.focus_mode = match code {
                            0 => Some("MF".into()),
                            2 => Some("AF-S".into()),
                            3 => Some("AF-C".into()),
                            4 => Some("AF-A".into()),
                            6 => Some("DMF".into()),
                            _ => None,
                        };
                    }
                }
            }
            0x2027 => {
                // Sony FocusLocation: [imageWidth, imageHeight, focusX, focusY]
                if entry.count >= 4 {
                    if let (Some(iw), Some(ih), Some(fx), Some(fy)) = (
                        entry.u16_at(0),
                        entry.u16_at(1),
                        entry.u16_at(2),
                        entry.u16_at(3),
                    ) {
                        if iw > 0 && ih > 0 && fx <= iw && fy <= ih {
                            info.af_points.push(AfFocusPoint {
                                x: f32::from(fx) / f32::from(iw),
                                y: f32::from(fy) / f32::from(ih),
                                width: 0.055,
                                height: 0.055,
                                active: true,
                            });
                        }
                    }
                }
            }
            0xB020 => {
                if let Some(style) = entry.ascii_string() {
                    if style != "None" && !style.is_empty() {
                        info.film_simulation = Some(style);
                    }
                }
            }
            _ => {}
        }
    }
    info
}

fn parse_canon_af_info(entry: &IfdEntry<'_>) -> Vec<AfFocusPoint> {
    // Canon AFInfo2 (0x0026) / AFInfo3 (0x003C):
    // [2]=NumAFPoints, [3]=ValidAFPoints, [6]=AFImageWidth, [7]=AFImageHeight
    if entry.count < 12 {
        return Vec::new();
    }
    let (Some(num_points), Some(valid_points), Some(af_w), Some(af_h)) = (
        entry.u16_at(2).map(usize::from),
        entry.u16_at(3).map(usize::from),
        entry.u16_at(6),
        entry.u16_at(7),
    ) else {
        return Vec::new();
    };
    if num_points == 0 || num_points > 512 || af_w == 0 || af_h == 0 {
        return Vec::new();
    }
    let count = valid_points.min(num_points);
    let widths_off = 8_usize;
    let heights_off = widths_off + num_points;
    let xs_off = heights_off + num_points;
    let ys_off = xs_off + num_points;
    let active_mask_off = ys_off + num_points;
    let mask_words = num_points.div_ceil(16);
    if active_mask_off + mask_words > entry.count {
        return Vec::new();
    }

    let mut active_points = Vec::new();
    let af_wf = f32::from(af_w);
    let af_hf = f32::from(af_h);
    for i in 0..count {
        let word = entry.u16_at(active_mask_off + (i / 16)).unwrap_or(0);
        let is_active = (word & (1_u16 << (i % 16))) != 0;
        if !is_active {
            continue;
        }
        let (Some(pw), Some(ph), Some(px), Some(py)) = (
            entry.u16_at(widths_off + i),
            entry.u16_at(heights_off + i),
            entry.i16_at(xs_off + i),
            entry.i16_at(ys_off + i),
        ) else {
            continue;
        };
        let cx = (0.5 + f32::from(px) / af_wf).clamp(0.0, 1.0);
        let cy = (0.5 - f32::from(py) / af_hf).clamp(0.0, 1.0);
        let bw = (f32::from(pw) / af_wf).clamp(0.02, 0.40);
        let bh = (f32::from(ph) / af_hf).clamp(0.02, 0.40);
        active_points.push(AfFocusPoint {
            x: cx,
            y: cy,
            width: bw,
            height: bh,
            active: true,
        });
        if active_points.len() >= MAX_AF_POINTS {
            break;
        }
    }
    active_points
}

fn parse_canon(note: &[u8]) -> MakerNoteInfo {
    let mut info = MakerNoteInfo::default();
    let entries = parse_ifd(note, 0, 0, Endian::Little);
    for entry in entries {
        match entry.tag {
            0x0001 => {
                // CanonCameraSettings: index 7 = FocusMode
                if let Some(code) = entry.u16_at(7) {
                    info.focus_mode = match code {
                        0 => Some("One-Shot AF".into()),
                        1 => Some("AI Servo AF".into()),
                        2 => Some("AI Focus AF".into()),
                        3 => Some("MF".into()),
                        4 => Some("Single AF".into()),
                        5 => Some("Continuous AF".into()),
                        _ => None,
                    };
                }
            }
            0x0026 | 0x003C if info.af_points.is_empty() => {
                info.af_points = parse_canon_af_info(&entry);
            }
            _ => {}
        }
    }
    info
}

fn parse_nikon(note: &[u8]) -> MakerNoteInfo {
    let mut info = MakerNoteInfo::default();
    let (base_offset, endian, ifd_offset) = if note.len() >= 18 && note.starts_with(b"Nikon\0") {
        let tiff_start = 10;
        let endian = match &note[tiff_start..tiff_start + 2] {
            b"II" => Endian::Little,
            b"MM" => Endian::Big,
            _ => return info,
        };
        let Some(rel_ifd) = endian
            .u32(&note[tiff_start + 4..tiff_start + 8])
            .map(|v| v as usize)
        else {
            return info;
        };
        let Some(abs_ifd) = tiff_start.checked_add(rel_ifd) else {
            return info;
        };
        (tiff_start, endian, abs_ifd)
    } else {
        (0, Endian::Little, 0)
    };

    let entries = parse_ifd(note, base_offset, ifd_offset, endian);
    for entry in entries {
        match entry.tag {
            0x0007 => {
                if let Some(mode) = entry.ascii_string() {
                    info.focus_mode = Some(mode);
                }
            }
            0x00A7 => {
                if let Some(count) = entry.u32_value() {
                    if count > 0 {
                        info.shutter_count = Some(count);
                    }
                }
            }
            0x0023 => {
                // Nikon PictureControlData: name starts at byte 8 (up to 20 ASCII bytes).
                if let Some(slice) = entry.raw.get(8..28) {
                    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                    if let Ok(name) = std::str::from_utf8(&slice[..end]) {
                        let trimmed = name.trim();
                        if !trimmed.is_empty()
                            && trimmed.chars().all(|c| c.is_ascii_graphic() || c == ' ')
                        {
                            info.film_simulation = Some(trimmed.to_string());
                        }
                    }
                }
            }
            0x00B7 => {
                // Nikon AFInfo2: v0100/v0200/v0300 primary AF point coordinates when present.
                // Check standard v0100/v0200 PrimaryAFPoint byte at index 6 for center/grid hint.
                if info.af_points.is_empty() && entry.raw.len() >= 16 {
                    // Check for explicit 16-bit AF area (AFImageWidth/Height + AreaX/Y) in v0200+ (len >= 30)
                    if entry.raw.len() >= 30
                        && (&entry.raw[0..4] == b"0200" || &entry.raw[0..4] == b"0300")
                    {
                        let (Some(iw), Some(ih), Some(ax), Some(ay), Some(aw), Some(ah)) = (
                            endian.u16(&entry.raw[16..18]),
                            endian.u16(&entry.raw[18..20]),
                            endian.u16(&entry.raw[20..22]),
                            endian.u16(&entry.raw[22..24]),
                            endian.u16(&entry.raw[24..26]),
                            endian.u16(&entry.raw[26..28]),
                        ) else {
                            continue;
                        };
                        if iw > 0 && ih > 0 && ax <= iw && ay <= ih {
                            info.af_points.push(AfFocusPoint {
                                x: f32::from(ax) / f32::from(iw),
                                y: f32::from(ay) / f32::from(ih),
                                width: (f32::from(aw) / f32::from(iw)).clamp(0.03, 0.40),
                                height: (f32::from(ah) / f32::from(ih)).clamp(0.03, 0.40),
                                active: true,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }
    info
}

fn parse_subject_area(values: &[u32], image_dims: Option<(u32, u32)>) -> Option<AfFocusPoint> {
    let (iw, ih) = image_dims?;
    if iw == 0 || ih == 0 || values.len() < 2 {
        return None;
    }
    let iwf = iw as f32;
    let ihf = ih as f32;
    let x = values[0] as f32 / iwf;
    let y = values[1] as f32 / ihf;
    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
        return None;
    }
    let (w, h) = match values.len() {
        3 => {
            let d = values[2] as f32;
            ((d / iwf).clamp(0.02, 0.5), (d / ihf).clamp(0.02, 0.5))
        }
        4.. => (
            (values[2] as f32 / iwf).clamp(0.02, 0.5),
            (values[3] as f32 / ihf).clamp(0.02, 0.5),
        ),
        _ => (0.055, 0.055),
    };
    Some(AfFocusPoint {
        x,
        y,
        width: w,
        height: h,
        active: true,
    })
}

/// Parses brand-specific MakerNotes (Fujifilm, Sony, Canon, Nikon) and falls back to
/// standard EXIF SubjectArea, applying EXIF orientation so AF overlays match display pixels.
pub fn parse_makernotes(
    make: Option<&str>,
    maker_note: Option<&[u8]>,
    subject_area: Option<&[u32]>,
    image_dims: Option<(u32, u32)>,
    orientation: u16,
) -> MakerNoteInfo {
    let upper_make = make.unwrap_or_default().to_ascii_uppercase();
    let mut info = if let Some(bytes) = maker_note {
        if bytes.starts_with(b"FUJIFILM") || upper_make.contains("FUJIFILM") {
            parse_fujifilm(bytes, image_dims)
        } else if bytes.starts_with(b"Nikon\0") || upper_make.contains("NIKON") {
            parse_nikon(bytes)
        } else if bytes.starts_with(b"SONY") || upper_make.contains("SONY") {
            parse_sony(bytes)
        } else if upper_make.contains("CANON") {
            parse_canon(bytes)
        } else {
            MakerNoteInfo::default()
        }
    } else {
        MakerNoteInfo::default()
    };

    if info.af_points.is_empty() {
        if let Some(area) = subject_area {
            if let Some(point) = parse_subject_area(area, image_dims) {
                info.af_points.push(point);
            }
        }
    }

    info.af_points = info
        .af_points
        .into_iter()
        .take(MAX_AF_POINTS)
        .map(|point| orient_af_point(point, orientation))
        .collect();

    info
}
