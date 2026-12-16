use std::f64::consts::PI;

struct OfflineCity {
    country: &'static str,
    city: &'static str,
    lat: f64,
    lon: f64,
}

const MAX_MATCH_KM: f64 = 160.0;

/// Compact 100% offline world cities & travel/photography hotspots index (zero network).
const OFFLINE_CITIES: &[OfflineCity] = &[
    // Taiwan
    OfflineCity {
        country: "台灣",
        city: "台北",
        lat: 25.0330,
        lon: 121.5654,
    },
    OfflineCity {
        country: "台灣",
        city: "新北",
        lat: 25.0120,
        lon: 121.4657,
    },
    OfflineCity {
        country: "台灣",
        city: "基隆",
        lat: 25.1276,
        lon: 121.7392,
    },
    OfflineCity {
        country: "台灣",
        city: "桃園",
        lat: 24.9936,
        lon: 121.3010,
    },
    OfflineCity {
        country: "台灣",
        city: "新竹",
        lat: 24.8138,
        lon: 120.9675,
    },
    OfflineCity {
        country: "台灣",
        city: "苗栗",
        lat: 24.5602,
        lon: 120.8214,
    },
    OfflineCity {
        country: "台灣",
        city: "台中",
        lat: 24.1477,
        lon: 120.6736,
    },
    OfflineCity {
        country: "台灣",
        city: "彰化",
        lat: 24.0518,
        lon: 120.5161,
    },
    OfflineCity {
        country: "台灣",
        city: "南投",
        lat: 23.9610,
        lon: 120.9719,
    },
    OfflineCity {
        country: "台灣",
        city: "雲林",
        lat: 23.7092,
        lon: 120.4313,
    },
    OfflineCity {
        country: "台灣",
        city: "嘉義",
        lat: 23.4801,
        lon: 120.4491,
    },
    OfflineCity {
        country: "台灣",
        city: "台南",
        lat: 22.9997,
        lon: 120.2270,
    },
    OfflineCity {
        country: "台灣",
        city: "高雄",
        lat: 22.6273,
        lon: 120.3014,
    },
    OfflineCity {
        country: "台灣",
        city: "屏東",
        lat: 22.5519,
        lon: 120.5488,
    },
    OfflineCity {
        country: "台灣",
        city: "墾丁",
        lat: 21.9449,
        lon: 120.7987,
    },
    OfflineCity {
        country: "台灣",
        city: "宜蘭",
        lat: 24.7021,
        lon: 121.7378,
    },
    OfflineCity {
        country: "台灣",
        city: "花蓮",
        lat: 23.9872,
        lon: 121.6016,
    },
    OfflineCity {
        country: "台灣",
        city: "台東",
        lat: 22.7583,
        lon: 121.1444,
    },
    OfflineCity {
        country: "台灣",
        city: "澎湖",
        lat: 23.5712,
        lon: 119.5793,
    },
    OfflineCity {
        country: "台灣",
        city: "金門",
        lat: 24.4493,
        lon: 118.3767,
    },
    OfflineCity {
        country: "台灣",
        city: "馬祖",
        lat: 26.1506,
        lon: 119.9289,
    },
    // Japan
    OfflineCity {
        country: "日本",
        city: "東京",
        lat: 35.6762,
        lon: 139.6503,
    },
    OfflineCity {
        country: "日本",
        city: "橫濱",
        lat: 35.4437,
        lon: 139.6380,
    },
    OfflineCity {
        country: "日本",
        city: "箱根／富士",
        lat: 35.2324,
        lon: 139.1069,
    },
    OfflineCity {
        country: "日本",
        city: "京都",
        lat: 35.0116,
        lon: 135.7681,
    },
    OfflineCity {
        country: "日本",
        city: "大阪",
        lat: 34.6937,
        lon: 135.5023,
    },
    OfflineCity {
        country: "日本",
        city: "奈良",
        lat: 34.6851,
        lon: 135.8048,
    },
    OfflineCity {
        country: "日本",
        city: "神戶",
        lat: 34.6901,
        lon: 135.1955,
    },
    OfflineCity {
        country: "日本",
        city: "名古屋",
        lat: 35.1815,
        lon: 136.9066,
    },
    OfflineCity {
        country: "日本",
        city: "金澤",
        lat: 36.5613,
        lon: 136.6562,
    },
    OfflineCity {
        country: "日本",
        city: "札幌",
        lat: 43.0618,
        lon: 141.3545,
    },
    OfflineCity {
        country: "日本",
        city: "函館",
        lat: 41.7687,
        lon: 140.7288,
    },
    OfflineCity {
        country: "日本",
        city: "旭川／富良野",
        lat: 43.7706,
        lon: 142.3650,
    },
    OfflineCity {
        country: "日本",
        city: "仙台",
        lat: 38.2682,
        lon: 140.8694,
    },
    OfflineCity {
        country: "日本",
        city: "廣島",
        lat: 34.3853,
        lon: 132.4553,
    },
    OfflineCity {
        country: "日本",
        city: "福岡",
        lat: 33.5902,
        lon: 130.4017,
    },
    OfflineCity {
        country: "日本",
        city: "熊本",
        lat: 32.8031,
        lon: 130.7079,
    },
    OfflineCity {
        country: "日本",
        city: "長崎",
        lat: 32.7503,
        lon: 129.8779,
    },
    OfflineCity {
        country: "日本",
        city: "沖繩那霸",
        lat: 26.2124,
        lon: 127.6809,
    },
    OfflineCity {
        country: "日本",
        city: "石垣島",
        lat: 24.3407,
        lon: 124.1556,
    },
    // East & Southeast Asia
    OfflineCity {
        country: "香港",
        city: "香港",
        lat: 22.3193,
        lon: 114.1694,
    },
    OfflineCity {
        country: "澳門",
        city: "澳門",
        lat: 22.1987,
        lon: 113.5439,
    },
    OfflineCity {
        country: "中國",
        city: "北京",
        lat: 39.9042,
        lon: 116.4074,
    },
    OfflineCity {
        country: "中國",
        city: "上海",
        lat: 31.2304,
        lon: 121.4737,
    },
    OfflineCity {
        country: "中國",
        city: "深圳",
        lat: 22.5431,
        lon: 114.0579,
    },
    OfflineCity {
        country: "中國",
        city: "廣州",
        lat: 23.1291,
        lon: 113.2644,
    },
    OfflineCity {
        country: "中國",
        city: "杭州",
        lat: 30.2741,
        lon: 120.1551,
    },
    OfflineCity {
        country: "中國",
        city: "成都",
        lat: 30.5728,
        lon: 104.0668,
    },
    OfflineCity {
        country: "中國",
        city: "重慶",
        lat: 29.4316,
        lon: 106.9123,
    },
    OfflineCity {
        country: "中國",
        city: "西安",
        lat: 34.3416,
        lon: 108.9398,
    },
    OfflineCity {
        country: "中國",
        city: "廈門",
        lat: 24.4798,
        lon: 118.0894,
    },
    OfflineCity {
        country: "中國",
        city: "昆明",
        lat: 25.0389,
        lon: 102.7183,
    },
    OfflineCity {
        country: "中國",
        city: "麗江",
        lat: 26.8721,
        lon: 100.2299,
    },
    OfflineCity {
        country: "韓國",
        city: "首爾",
        lat: 37.5665,
        lon: 126.9780,
    },
    OfflineCity {
        country: "韓國",
        city: "釜山",
        lat: 35.1796,
        lon: 129.0756,
    },
    OfflineCity {
        country: "韓國",
        city: "濟州",
        lat: 33.4996,
        lon: 126.5312,
    },
    OfflineCity {
        country: "新加坡",
        city: "新加坡",
        lat: 1.3521,
        lon: 103.8198,
    },
    OfflineCity {
        country: "馬來西亞",
        city: "吉隆坡",
        lat: 3.1390,
        lon: 101.6869,
    },
    OfflineCity {
        country: "馬來西亞",
        city: "檳城",
        lat: 5.4141,
        lon: 100.3288,
    },
    OfflineCity {
        country: "馬來西亞",
        city: "亞庇",
        lat: 5.9804,
        lon: 116.0735,
    },
    OfflineCity {
        country: "泰國",
        city: "曼谷",
        lat: 13.7563,
        lon: 100.5018,
    },
    OfflineCity {
        country: "泰國",
        city: "清邁",
        lat: 18.7883,
        lon: 98.9853,
    },
    OfflineCity {
        country: "泰國",
        city: "普吉島",
        lat: 7.8804,
        lon: 98.3923,
    },
    OfflineCity {
        country: "越南",
        city: "胡志明市",
        lat: 10.8231,
        lon: 106.6297,
    },
    OfflineCity {
        country: "越南",
        city: "河內",
        lat: 21.0285,
        lon: 105.8542,
    },
    OfflineCity {
        country: "越南",
        city: "峴港",
        lat: 16.0544,
        lon: 108.2022,
    },
    OfflineCity {
        country: "印尼",
        city: "峇里島",
        lat: -8.4095,
        lon: 115.1889,
    },
    OfflineCity {
        country: "印尼",
        city: "雅加達",
        lat: -6.2088,
        lon: 106.8456,
    },
    OfflineCity {
        country: "菲律賓",
        city: "馬尼拉",
        lat: 14.5995,
        lon: 120.9842,
    },
    OfflineCity {
        country: "菲律賓",
        city: "宿霧",
        lat: 10.3157,
        lon: 123.8854,
    },
    OfflineCity {
        country: "印度",
        city: "新德里",
        lat: 28.6139,
        lon: 77.2090,
    },
    OfflineCity {
        country: "印度",
        city: "孟買",
        lat: 19.0760,
        lon: 72.8777,
    },
    OfflineCity {
        country: "尼泊爾",
        city: "加德滿都",
        lat: 27.7172,
        lon: 85.3240,
    },
    // Europe
    OfflineCity {
        country: "英國",
        city: "倫敦",
        lat: 51.5072,
        lon: -0.1276,
    },
    OfflineCity {
        country: "英國",
        city: "愛丁堡",
        lat: 55.9533,
        lon: -3.1883,
    },
    OfflineCity {
        country: "英國",
        city: "曼徹斯特",
        lat: 53.4808,
        lon: -2.2426,
    },
    OfflineCity {
        country: "法國",
        city: "巴黎",
        lat: 48.8566,
        lon: 2.3522,
    },
    OfflineCity {
        country: "法國",
        city: "尼斯",
        lat: 43.7102,
        lon: 7.2620,
    },
    OfflineCity {
        country: "法國",
        city: "里昂",
        lat: 45.7640,
        lon: 4.8357,
    },
    OfflineCity {
        country: "德國",
        city: "柏林",
        lat: 52.5200,
        lon: 13.4050,
    },
    OfflineCity {
        country: "德國",
        city: "慕尼黑",
        lat: 48.1351,
        lon: 11.5820,
    },
    OfflineCity {
        country: "德國",
        city: "法蘭克福",
        lat: 50.1109,
        lon: 8.6821,
    },
    OfflineCity {
        country: "義大利",
        city: "羅馬",
        lat: 41.9028,
        lon: 12.4964,
    },
    OfflineCity {
        country: "義大利",
        city: "米蘭",
        lat: 45.4642,
        lon: 9.1900,
    },
    OfflineCity {
        country: "義大利",
        city: "威尼斯",
        lat: 45.4408,
        lon: 12.3155,
    },
    OfflineCity {
        country: "義大利",
        city: "佛羅倫斯",
        lat: 43.7696,
        lon: 11.2558,
    },
    OfflineCity {
        country: "義大利",
        city: "多洛米蒂",
        lat: 46.5405,
        lon: 12.1357,
    },
    OfflineCity {
        country: "西班牙",
        city: "巴塞隆納",
        lat: 41.3874,
        lon: 2.1686,
    },
    OfflineCity {
        country: "西班牙",
        city: "馬德里",
        lat: 40.4168,
        lon: -3.7038,
    },
    OfflineCity {
        country: "葡萄牙",
        city: "里斯本",
        lat: 38.7223,
        lon: -9.1393,
    },
    OfflineCity {
        country: "瑞士",
        city: "蘇黎世",
        lat: 47.3769,
        lon: 8.5417,
    },
    OfflineCity {
        country: "瑞士",
        city: "少女峰／因特拉肯",
        lat: 46.6863,
        lon: 7.8632,
    },
    OfflineCity {
        country: "瑞士",
        city: "策馬特",
        lat: 46.0207,
        lon: 7.7491,
    },
    OfflineCity {
        country: "奧地利",
        city: "維也納",
        lat: 48.2082,
        lon: 16.3738,
    },
    OfflineCity {
        country: "奧地利",
        city: "薩爾斯堡",
        lat: 47.8095,
        lon: 13.0550,
    },
    OfflineCity {
        country: "荷蘭",
        city: "阿姆斯特丹",
        lat: 52.3676,
        lon: 4.9041,
    },
    OfflineCity {
        country: "比利時",
        city: "布魯塞爾",
        lat: 50.8503,
        lon: 4.3517,
    },
    OfflineCity {
        country: "捷克",
        city: "布拉格",
        lat: 50.0755,
        lon: 14.4378,
    },
    OfflineCity {
        country: "匈牙利",
        city: "布達佩斯",
        lat: 47.4979,
        lon: 19.0402,
    },
    OfflineCity {
        country: "希臘",
        city: "雅典",
        lat: 37.9838,
        lon: 23.7275,
    },
    OfflineCity {
        country: "希臘",
        city: "聖托里尼",
        lat: 36.3932,
        lon: 25.4615,
    },
    OfflineCity {
        country: "土耳其",
        city: "伊斯坦堡",
        lat: 41.0082,
        lon: 28.9784,
    },
    OfflineCity {
        country: "土耳其",
        city: "卡帕多奇亞",
        lat: 38.6431,
        lon: 34.8289,
    },
    OfflineCity {
        country: "冰島",
        city: "雷克雅維克",
        lat: 64.1466,
        lon: -21.9426,
    },
    OfflineCity {
        country: "挪威",
        city: "奧斯陸",
        lat: 59.9139,
        lon: 10.7522,
    },
    OfflineCity {
        country: "挪威",
        city: "羅浮敦群島",
        lat: 68.2086,
        lon: 13.8829,
    },
    OfflineCity {
        country: "挪威",
        city: "特羅姆瑟",
        lat: 69.6492,
        lon: 18.9553,
    },
    OfflineCity {
        country: "瑞典",
        city: "斯德哥爾摩",
        lat: 59.3293,
        lon: 18.0686,
    },
    OfflineCity {
        country: "丹麥",
        city: "哥本哈根",
        lat: 55.6761,
        lon: 12.5683,
    },
    OfflineCity {
        country: "芬蘭",
        city: "赫爾辛基",
        lat: 60.1699,
        lon: 24.9384,
    },
    OfflineCity {
        country: "芬蘭",
        city: "羅瓦涅米",
        lat: 66.5039,
        lon: 25.7294,
    },
    OfflineCity {
        country: "克羅埃西亞",
        city: "杜布羅夫尼克",
        lat: 42.6507,
        lon: 18.0944,
    },
    // North & South America
    OfflineCity {
        country: "美國",
        city: "紐約",
        lat: 40.7128,
        lon: -74.0060,
    },
    OfflineCity {
        country: "美國",
        city: "波士頓",
        lat: 42.3601,
        lon: -71.0589,
    },
    OfflineCity {
        country: "美國",
        city: "華盛頓",
        lat: 38.9072,
        lon: -77.0369,
    },
    OfflineCity {
        country: "美國",
        city: "邁阿密",
        lat: 25.7617,
        lon: -80.1918,
    },
    OfflineCity {
        country: "美國",
        city: "芝加哥",
        lat: 41.8781,
        lon: -87.6298,
    },
    OfflineCity {
        country: "美國",
        city: "丹佛",
        lat: 39.7392,
        lon: -104.9903,
    },
    OfflineCity {
        country: "美國",
        city: "拉斯維加斯",
        lat: 36.1699,
        lon: -115.1398,
    },
    OfflineCity {
        country: "美國",
        city: "洛杉磯",
        lat: 34.0522,
        lon: -118.2437,
    },
    OfflineCity {
        country: "美國",
        city: "舊金山",
        lat: 37.7749,
        lon: -122.4194,
    },
    OfflineCity {
        country: "美國",
        city: "優勝美地",
        lat: 37.8651,
        lon: -119.5383,
    },
    OfflineCity {
        country: "美國",
        city: "西雅圖",
        lat: 47.6062,
        lon: -122.3321,
    },
    OfflineCity {
        country: "美國",
        city: "夏威夷檀香山",
        lat: 21.3069,
        lon: -157.8583,
    },
    OfflineCity {
        country: "美國",
        city: "阿拉斯加費爾班克斯",
        lat: 64.8378,
        lon: -147.7164,
    },
    OfflineCity {
        country: "加拿大",
        city: "溫哥華",
        lat: 49.2827,
        lon: -123.1207,
    },
    OfflineCity {
        country: "加拿大",
        city: "班夫",
        lat: 51.1784,
        lon: -115.5708,
    },
    OfflineCity {
        country: "加拿大",
        city: "多倫多",
        lat: 43.6532,
        lon: -79.3832,
    },
    OfflineCity {
        country: "加拿大",
        city: "蒙特婁",
        lat: 45.5017,
        lon: -73.5673,
    },
    OfflineCity {
        country: "加拿大",
        city: "黃刀鎮",
        lat: 62.4540,
        lon: -114.3718,
    },
    OfflineCity {
        country: "墨西哥",
        city: "墨西哥城",
        lat: 19.4326,
        lon: -99.1332,
    },
    OfflineCity {
        country: "秘魯",
        city: "庫斯科／馬丘比丘",
        lat: -13.5319,
        lon: -71.9675,
    },
    OfflineCity {
        country: "巴西",
        city: "里約熱內盧",
        lat: -22.9068,
        lon: -43.1729,
    },
    OfflineCity {
        country: "阿根廷",
        city: "布宜諾斯艾利斯",
        lat: -34.6037,
        lon: -58.3816,
    },
    OfflineCity {
        country: "智利",
        city: "百內國家公園",
        lat: -50.9423,
        lon: -73.4068,
    },
    // Oceania, Middle East & Africa
    OfflineCity {
        country: "澳洲",
        city: "雪梨",
        lat: -33.8688,
        lon: 151.2093,
    },
    OfflineCity {
        country: "澳洲",
        city: "墨爾本",
        lat: -37.8136,
        lon: 144.9631,
    },
    OfflineCity {
        country: "澳洲",
        city: "布里斯本",
        lat: -27.4705,
        lon: 153.0260,
    },
    OfflineCity {
        country: "澳洲",
        city: "伯斯",
        lat: -31.9505,
        lon: 115.8605,
    },
    OfflineCity {
        country: "紐西蘭",
        city: "奧克蘭",
        lat: -36.8509,
        lon: 174.7645,
    },
    OfflineCity {
        country: "紐西蘭",
        city: "皇后鎮",
        lat: -45.0312,
        lon: 168.6626,
    },
    OfflineCity {
        country: "紐西蘭",
        city: "基督城",
        lat: -43.5321,
        lon: 172.6362,
    },
    OfflineCity {
        country: "阿聯",
        city: "杜拜",
        lat: 25.2048,
        lon: 55.2708,
    },
    OfflineCity {
        country: "阿聯",
        city: "阿布達比",
        lat: 24.4539,
        lon: 54.3773,
    },
    OfflineCity {
        country: "埃及",
        city: "開羅",
        lat: 30.0444,
        lon: 31.2357,
    },
    OfflineCity {
        country: "摩洛哥",
        city: "馬拉喀什",
        lat: 31.6295,
        lon: -7.9811,
    },
    OfflineCity {
        country: "南非",
        city: "開普敦",
        lat: -33.9249,
        lon: 18.4241,
    },
    OfflineCity {
        country: "肯亞",
        city: "奈洛比",
        lat: -1.2921,
        lon: 36.8219,
    },
];

fn dms_to_decimal(rationals: &[exif::Rational]) -> Option<f64> {
    if rationals.is_empty() {
        return None;
    }
    let to_f64 = |r: exif::Rational| -> Option<f64> {
        if r.denom == 0 {
            return None;
        }
        let val = f64::from(r.num) / f64::from(r.denom);
        val.is_finite().then_some(val)
    };
    let deg = to_f64(rationals[0])?;
    let min = rationals.get(1).copied().and_then(to_f64).unwrap_or(0.0);
    let sec = rationals.get(2).copied().and_then(to_f64).unwrap_or(0.0);
    let decimal = deg + min / 60.0 + sec / 3600.0;
    decimal.is_finite().then_some(decimal)
}

fn gps_ref_char(exif: &exif::Exif, tag: exif::Tag) -> Option<char> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    let text = field.display_value().to_string();
    text.chars()
        .find(|ch| ch.is_ascii_alphabetic())
        .map(|ch| ch.to_ascii_uppercase())
}

/// Parses EXIF GPS coordinates into signed decimal `(latitude, longitude)`.
pub fn parse_exif_gps(exif: &exif::Exif) -> Option<(f64, f64)> {
    let lat_field = exif.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)?;
    let lon_field = exif.get_field(exif::Tag::GPSLongitude, exif::In::PRIMARY)?;
    let lat_rats = match &lat_field.value {
        exif::Value::Rational(v) => v.as_slice(),
        _ => return None,
    };
    let lon_rats = match &lon_field.value {
        exif::Value::Rational(v) => v.as_slice(),
        _ => return None,
    };
    let mut lat = dms_to_decimal(lat_rats)?;
    let mut lon = dms_to_decimal(lon_rats)?;
    if gps_ref_char(exif, exif::Tag::GPSLatitudeRef) == Some('S') {
        lat = -lat.abs();
    }
    if gps_ref_char(exif, exif::Tag::GPSLongitudeRef) == Some('W') {
        lon = -lon.abs();
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    // Reject bogus (0, 0) null-island EXIF placeholders written by some cameras without GPS lock.
    if lat.abs() < 1e-6 && lon.abs() < 1e-6 {
        return None;
    }
    Some((lat, lon))
}

fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_KM: f64 = 6371.0;
    let d_lat = (lat2 - lat1) * (PI / 180.0);
    let d_lon = (lon2 - lon1) * (PI / 180.0);
    let r_lat1 = lat1 * (PI / 180.0);
    let r_lat2 = lat2 * (PI / 180.0);
    let a = (d_lat / 2.0).sin().powi(2) + r_lat1.cos() * r_lat2.cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).max(0.0).sqrt());
    EARTH_RADIUS_KM * c
}

/// Offline nearest-city reverse geocoding (100% local, zero network).
pub fn reverse_geocode_offline(lat: f64, lon: f64) -> String {
    let mut best: Option<(&OfflineCity, f64)> = None;
    for city in OFFLINE_CITIES {
        let dist = haversine_km(lat, lon, city.lat, city.lon);
        if dist <= MAX_MATCH_KM && best.is_none_or(|(_, best_d)| dist < best_d) {
            best = Some((city, dist));
        }
    }
    if let Some((city, _)) = best {
        if city.country == city.city {
            city.city.to_string()
        } else {
            format!("{} · {}", city.country, city.city)
        }
    } else {
        let ns = if lat >= 0.0 { "N" } else { "S" };
        let ew = if lon >= 0.0 { "E" } else { "W" };
        format!("{:.3}°{}, {:.3}°{}", lat.abs(), ns, lon.abs(), ew)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_reverse_geocodes_major_cities_and_remote_coordinates() {
        assert_eq!(reverse_geocode_offline(25.034, 121.564), "台灣 · 台北");
        assert_eq!(reverse_geocode_offline(35.012, 135.768), "日本 · 京都");
        assert_eq!(reverse_geocode_offline(48.858, 2.294), "法國 · 巴黎");
        assert_eq!(reverse_geocode_offline(-33.856, 151.215), "澳洲 · 雪梨");
        assert_eq!(reverse_geocode_offline(40.758, -73.985), "美國 · 紐約");
        // Mid-Pacific ocean falls back cleanly to formatted coordinates.
        let ocean = reverse_geocode_offline(0.5, -160.25);
        assert_eq!(ocean, "0.500°N, 160.250°W");
    }

    #[test]
    fn dms_conversion_rejects_zero_denominator() {
        let valid = [
            exif::Rational { num: 25, denom: 1 },
            exif::Rational { num: 2, denom: 1 },
            exif::Rational { num: 0, denom: 1 },
        ];
        let dec = dms_to_decimal(&valid).expect("valid DMS");
        assert!((dec - 25.0333333).abs() < 1e-4);

        let zero_denom = [exif::Rational { num: 25, denom: 0 }];
        assert!(dms_to_decimal(&zero_denom).is_none());
    }
}
