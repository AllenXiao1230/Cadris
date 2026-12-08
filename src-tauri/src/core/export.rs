use crate::{core::paths::validate_relative_path, models::ExportRequest};
use rusqlite::Connection;
use std::{collections::BTreeMap, fs, path::PathBuf};

pub type ExportRow = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    u8,
);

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

pub fn read_export_rows(connection: &Connection) -> Result<Vec<ExportRow>, String> {
    let mut statement = connection
        .prepare_cached(
            "SELECT p.relative_path, p.name, p.extension, p.camera, p.lens, p.captured_at, d.decision, d.rating
             FROM library_photos p LEFT JOIN decisions d ON d.relative_path = p.relative_path ORDER BY p.relative_path",
        )
        .map_err(|error| format!("無法準備匯出：{error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?
                    .unwrap_or_else(|| "unreviewed".into()),
                row.get::<_, Option<u8>>(7)?.unwrap_or(0),
            ))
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
                "relative_path,name,extension,camera,lens,captured_at,decision,rating\n",
            );
            for row in rows {
                content.push_str(
                    &[
                        row.0,
                        row.1,
                        row.2,
                        row.3.unwrap_or_default(),
                        row.4.unwrap_or_default(),
                        row.5.unwrap_or_default(),
                        row.6,
                        row.7.to_string(),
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
                        "relativePath": row.0,
                        "name": row.1,
                        "extension": row.2,
                        "camera": row.3,
                        "lens": row.4,
                        "capturedAt": row.5,
                        "decision": row.6,
                        "rating": row.7
                    })
                })
                .collect::<Vec<_>>();
            fs::write(
                &destination,
                serde_json::to_string_pretty(&serde_json::json!({"schema": 1, "decisions": data}))
                    .map_err(|error| error.to_string())?,
            )
            .map_err(|error| format!("無法寫入 JSON：{error}"))?;
        }
        "xmp" => {
            let destination = destination.join("Cadris XMP");
            if destination.exists() {
                return Err("選取的位置已有 Cadris XMP 輸出資料夾，請選擇另一個位置".into());
            }
            // Deduplicate paired RAW+JPEG sidecars deterministically, rejecting unsafe paths first.
            let mut sidecars = BTreeMap::<PathBuf, (String, u8)>::new();
            for row in rows {
                let relative = validate_relative_path(&row.0)
                    .map_err(|_| format!("拒絕匯出不安全的相對路徑：{}", row.0))?;
                let sidecar = destination.join(relative).with_extension("xmp");
                if !sidecar.starts_with(&destination) {
                    return Err(format!("拒絕匯出超出目標資料夾的路徑：{}", row.0));
                }
                let replace =
                    sidecars
                        .get(&sidecar)
                        .is_none_or(|(existing_decision, existing_rating)| {
                            (decision_priority(&row.6), row.7)
                                > (decision_priority(existing_decision), *existing_rating)
                        });
                if replace {
                    sidecars.insert(sidecar, (row.6, row.7));
                }
            }
            fs::create_dir_all(&destination)
                .map_err(|error| format!("無法建立 XMP 輸出資料夾：{error}"))?;
            for (sidecar, (decision, rating)) in sidecars {
                if let Some(parent) = sidecar.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("無法建立 XMP 子資料夾：{error}"))?;
                }
                let label = match decision.as_str() {
                    "keep" => "Cadris Keep",
                    "reject" => "Cadris Reject",
                    _ => "",
                };
                let xmp = format!(
                    "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:Rating=\"{rating}\" xmp:Label=\"{label}\" /></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
                );
                fs::write(sidecar, xmp).map_err(|error| format!("無法寫入 XMP：{error}"))?;
            }
        }
        _ => return Err("不支援的匯出格式".into()),
    }
    Ok(())
}

#[cfg(test)]
pub fn export_library_decisions(
    connection: &Connection,
    request: ExportRequest,
) -> Result<(), String> {
    let rows = read_export_rows(connection)?;
    write_export_rows(rows, request)
}
