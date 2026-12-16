use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl CivilDateTime {
    /// Parses EXIF or ISO-like date-time strings such as:
    /// `2026:12:16 14:23:05`, `2026-12-16 14:23:05`, `2026-12-16T14:23:05`.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let digits: Vec<u32> = trimmed
            .split(|ch: char| !ch.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .take(6)
            .map(|part| part.parse::<u32>().ok())
            .collect::<Option<Vec<_>>>()?;
        if digits.len() < 6 {
            return None;
        }
        let year = i32::try_from(digits[0]).ok()?;
        let month = digits[1];
        let day = digits[2];
        let hour = digits[3];
        let minute = digits[4];
        let second = digits[5];
        if !(1900..=2999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
            || hour > 23
            || minute > 59
            || second > 59
        {
            return None;
        }
        let max_day = days_in_month(year, month);
        if day > max_day {
            return None;
        }
        Some(Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
        })
    }

    /// Converts a civil date-time (treated as wall-clock UTC-like linear timeline) to epoch seconds.
    /// Uses Howard Hinnant's O(1) civil calendar algorithm.
    pub fn to_epoch_seconds(self) -> i64 {
        let days = days_from_civil(self.year, self.month, self.day);
        days * 86_400
            + i64::from(self.hour) * 3_600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }

    pub fn from_epoch_seconds(epoch_secs: i64) -> Self {
        let days = epoch_secs.div_euclid(86_400);
        let secs_of_day = epoch_secs.rem_euclid(86_400) as u32;
        let (year, month, day) = civil_from_days(days);
        let hour = secs_of_day / 3_600;
        let minute = (secs_of_day % 3_600) / 60;
        let second = secs_of_day % 60;
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
    }

    pub fn add_seconds(self, offset_seconds: i64) -> Self {
        Self::from_epoch_seconds(self.to_epoch_seconds().saturating_add(offset_seconds))
    }

    pub fn format_display(self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    pub fn is_anomalous(self) -> Option<String> {
        if self.year < 2005 {
            return Some(format!(
                "拍攝年份過早（{:04}），疑似相機電池耗盡導致日期重置",
                self.year
            ));
        }
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if now_secs > 0 && self.to_epoch_seconds() > now_secs + 172_800 {
            return Some(format!(
                "拍攝時間晚於目前系統時間（{}），請確認相機日期或時區設定",
                self.format_display()
            ));
        }
        None
    }
}

pub fn parse_subsec_ms(raw: Option<&str>) -> u32 {
    let Some(text) = raw else {
        return 0;
    };
    let digits: String = text
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(3)
        .collect();
    match digits.len() {
        0 => 0,
        1 => digits.parse::<u32>().unwrap_or(0) * 100,
        2 => digits.parse::<u32>().unwrap_or(0) * 10,
        _ => digits.parse::<u32>().unwrap_or(0),
    }
}

pub fn format_subsec_token(raw: Option<&str>) -> String {
    let Some(text) = raw else {
        return "00".into();
    };
    let digits: String = text
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(3)
        .collect();
    if digits.is_empty() {
        "00".into()
    } else if digits.len() == 1 {
        format!("{digits}0")
    } else {
        digits
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}
