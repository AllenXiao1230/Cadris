use crate::models::AppUpdateInfo;
use std::time::Duration;
use tauri_plugin_updater::UpdaterExt;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const CURRENT_APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AllenXiao1230/Cadris/releases/latest";
const GITHUB_UPDATER_ENDPOINT: &str =
    "https://github.com/AllenXiao1230/Cadris/releases/latest/download/latest.json";
const GITHUB_RELEASES_PAGE: &str = "https://github.com/AllenXiao1230/Cadris/releases";
const ALLOWED_RELEASE_URL_PREFIX: &str = "https://github.com/AllenXiao1230/Cadris/";

pub fn updater_pubkey() -> Option<&'static str> {
    option_env!("CADRIS_UPDATER_PUBKEY")
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn signed_updater_configured() -> bool {
    updater_pubkey().is_some()
}

#[derive(serde::Deserialize)]
struct GitHubReleaseResponse {
    tag_name: String,
    html_url: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, !p.is_empty()),
        None => (trimmed, false),
    };
    let core = core.split('+').next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some((major, minor, patch, pre))
}

pub(crate) fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some((cmaj, cmin, cpat, cpre)), Some((lmaj, lmin, lpat, lpre))) =
        (parse_semver(current), parse_semver(latest))
    else {
        return false;
    };
    match (lmaj, lmin, lpat).cmp(&(cmaj, cmin, cpat)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => cpre && !lpre,
    }
}

const MAX_UPDATE_RESPONSE_BYTES: u64 = 512 * 1024;

pub fn validate_release_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix(ALLOWED_RELEASE_URL_PREFIX) else {
        return Err("僅允許開啟官方 Cadris GitHub 發行頁面".into());
    };
    if rest.is_empty()
        || rest.contains("..")
        || rest.contains("//")
        || !rest
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '/' | '~'))
    {
        return Err("僅允許開啟官方 Cadris GitHub 發行頁面".into());
    }
    Ok(trimmed)
}

fn build_update_agent() -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(3)
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into()
}

pub fn check_latest_release() -> Result<AppUpdateInfo, String> {
    let agent = build_update_agent();
    let mut response = agent
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", &format!("Cadris/{CURRENT_APP_VERSION}"))
        .call()
        .map_err(|error| format!("無法連線至 GitHub 檢查更新：{error}"))?;

    let status = response.status().as_u16();
    if status == 404 {
        return Ok(AppUpdateInfo {
            current_version: CURRENT_APP_VERSION.into(),
            latest_version: None,
            has_update: false,
            can_install_in_app: false,
            release_url: GITHUB_RELEASES_PAGE.into(),
            release_notes: None,
            published_at: None,
            message: "目前尚未發布公開正式版，或已使用最新版本。".into(),
        });
    }
    if status != 200 {
        return Err(format!("GitHub 回傳狀態碼 {status}，請稍後再試"));
    }

    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_UPDATE_RESPONSE_BYTES)
        .read_to_string()
        .map_err(|error| format!("無法讀取更新資訊：{error}"))?;
    let parsed: GitHubReleaseResponse =
        serde_json::from_str(&body).map_err(|error| format!("無法解析更新資訊：{error}"))?;

    let latest_clean = parsed
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let has_update = is_newer_version(CURRENT_APP_VERSION, &latest_clean);
    let release_url = parsed
        .html_url
        .as_deref()
        .and_then(|url| validate_release_url(url).ok())
        .unwrap_or(GITHUB_RELEASES_PAGE)
        .to_string();
    let release_notes = parsed.body.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            let truncated: String = trimmed.chars().take(600).collect();
            Some(truncated)
        }
    });
    let message = if has_update {
        format!("發現新版本 v{latest_clean}（目前為 v{CURRENT_APP_VERSION}）")
    } else {
        format!("目前已是最新版本 v{CURRENT_APP_VERSION}")
    };

    Ok(AppUpdateInfo {
        current_version: CURRENT_APP_VERSION.into(),
        latest_version: Some(latest_clean),
        has_update,
        can_install_in_app: has_update && signed_updater_configured(),
        release_url,
        release_notes,
        published_at: parsed.published_at,
        message,
    })
}

pub async fn install_signed_update(app: tauri::AppHandle) -> Result<String, String> {
    let Some(pubkey) = updater_pubkey() else {
        return Err(
            "此版本未啟用應用程式內簽章更新金鑰，請點擊「前往下載」從 GitHub Releases 取得安裝檔。"
                .into(),
        );
    };
    let endpoint = tauri::Url::parse(GITHUB_UPDATER_ENDPOINT)
        .map_err(|error| format!("更新端點設定無效：{error}"))?;
    let updater = app
        .updater_builder()
        .pubkey(pubkey)
        .endpoints(vec![endpoint])
        .map_err(|error| format!("無法建立更新器端點：{error}"))?
        .build()
        .map_err(|error| format!("無法初始化簽章更新器：{error}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|error| format!("檢查簽章更新失敗：{error}"))?
    else {
        return Ok(format!("目前已是最新版本 v{CURRENT_APP_VERSION}"));
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| format!("下載或驗證簽章更新失敗：{error}"))?;
    app.restart();
}
