mod export;
mod images;
mod models;
mod scraper;

use chrono::Local;
use models::{
    AppState, ExportedPageRecord, ScrapePhase, ScrapeStatusResponse, SharedState,
    TestConnectionResponse, WikiExportBundle,
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize)]
pub struct EnvConfigResponse {
    pub found: bool,
    pub api_key: String,
    pub api_key_masked: String,
    pub source_path: Option<String>,
}

fn parse_env_var(content: &str, target_key: &str) -> Option<String> {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    for line in stripped.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed.strip_prefix("export ").unwrap_or(trimmed);
        let Some((k, v)) = body.split_once('=') else {
            continue;
        };
        if k.trim() != target_key {
            continue;
        }
        let val = v.trim();
        let unquoted = if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
            || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
        {
            &val[1..val.len() - 1]
        } else {
            val
        };
        let cleaned = unquoted.trim();
        if !cleaned.is_empty() {
            return Some(cleaned.to_string());
        }
    }
    None
}

fn find_dotenv_key(key: &str) -> Option<(String, PathBuf)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(exe_dir.join(".env"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(".env"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join(".env"));
        }
    }

    for path in candidates {
        if Path::new(&path).is_file() {
            if let Ok(content) = fs::read_to_string(&path) {
                if let Some(val) = parse_env_var(&content, key) {
                    return Some((val, path));
                }
            }
        }
    }
    None
}

#[tauri::command]
fn get_env_config() -> EnvConfigResponse {
    match find_dotenv_key("WIKI_API_KEY") {
        Some((api_key, path)) => {
            let masked = scraper::mask_api_key(&api_key);
            EnvConfigResponse {
                found: true,
                api_key,
                api_key_masked: masked,
                source_path: Some(path.to_string_lossy().to_string()),
            }
        }
        None => EnvConfigResponse {
            found: false,
            api_key: String::new(),
            api_key_masked: "(없음 / 공개 접근)".to_string(),
            source_path: None,
        },
    }
}

#[tauri::command]
async fn test_connection(
    url: String,
    api_key: String,
    timeout_secs: Option<u64>,
) -> TestConnectionResponse {
    scraper::test_connection(&url, &api_key, timeout_secs.unwrap_or(20)).await
}

#[tauri::command]
async fn start_scrape(
    state: State<'_, SharedState>,
    url: String,
    api_key: String,
    delay_ms: Option<u64>,
    timeout_secs: Option<u64>,
) -> Result<String, String> {
    if url.trim().is_empty() {
        return Err("대상 Wiki.js 서버 URL을 입력하세요.".to_string());
    }

    {
        let mut w = state.write().await;
        if w.status.phase == ScrapePhase::Running || w.status.phase == ScrapePhase::Stopping {
            return Err("이미 스크래핑 작업이 진행 중입니다.".to_string());
        }
        w.pages.clear();
        w.page_index.clear();
        w.stop_requested = false;
        w.output_path = None;
        w.status.phase = ScrapePhase::Running;
        w.status.source_url = url.trim().to_string();
        w.status.api_key_masked = scraper::mask_api_key(&api_key);
        w.status.output_dir = None;
        w.status.total = 0;
        w.status.completed = 0;
        w.status.failed_count = 0;
        w.status.images_downloaded = 0;
        w.status.images_failed = 0;
        w.status.current_page = None;
        w.status.failed.clear();
        w.status.logs.clear();
        w.status.started_at = Some(Local::now().to_rfc3339());
        w.status.finished_at = None;
        w.status.error = None;
    }

    let state_clone = state.inner().clone();
    tokio::spawn(async move {
        scraper::run_scrape_job(
            state_clone,
            url,
            api_key,
            delay_ms.unwrap_or(200),
            timeout_secs.unwrap_or(30),
        )
        .await;
    });

    Ok("스크래핑 작업을 시작했습니다.".to_string())
}

#[tauri::command]
async fn stop_scrape(state: State<'_, SharedState>) -> Result<String, String> {
    let mut w = state.write().await;
    if w.status.phase != ScrapePhase::Running {
        return Err("실행 중인 작업이 없습니다.".to_string());
    }
    w.stop_requested = true;
    w.status.phase = ScrapePhase::Stopping;
    Ok("중지 요청을 전달했습니다.".to_string())
}

#[tauri::command]
async fn get_scrape_status(state: State<'_, SharedState>) -> Result<ScrapeStatusResponse, String> {
    Ok(state.read().await.status.clone())
}

#[tauri::command]
async fn get_pages(state: State<'_, SharedState>) -> Result<WikiExportBundle, String> {
    let r = state.read().await;
    Ok(export::build_export_bundle(
        &r.status.source_url,
        r.status.output_dir.as_deref().unwrap_or(""),
        r.status.failed_count,
        &r.pages,
    ))
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    fs::read_to_string(&path).map_err(|e| format!("파일 읽기 실패 ({}): {}", path, e))
}

#[tauri::command]
async fn export_zip(
    state: State<'_, SharedState>,
    dest_path: String,
    pages_override: Option<Vec<ExportedPageRecord>>,
) -> Result<String, String> {
    let (pages, bundle, output_dir) = {
        let r = state.read().await;
        let pages = pages_override.unwrap_or_else(|| r.pages.clone());
        if pages.is_empty() {
            return Err("내보낼 페이지가 없습니다.".to_string());
        }
        let bundle = export::build_export_bundle(
            &r.status.source_url,
            r.status.output_dir.as_deref().unwrap_or(""),
            r.status.failed_count,
            &pages,
        );
        (pages, bundle, r.output_path.clone())
    };

    let bytes = tokio::task::spawn_blocking(move || {
        export::build_zip_bytes(&pages, &bundle, output_dir.as_deref())
    })
    .await
    .map_err(|e| format!("작업 실행 오류: {}", e))?
    .map_err(|e| format!("ZIP 생성 실패: {}", e))?;

    fs::write(&dest_path, bytes).map_err(|e| format!("파일 저장 실패: {}", e))?;
    Ok(dest_path)
}

#[tauri::command]
fn inline_local_assets(output_dir: String, html: String) -> String {
    use base64::Engine;
    use regex::Regex;

    let base = PathBuf::from(output_dir.trim());
    if !base.is_dir() {
        return html;
    }

    let Ok(re) = Regex::new(r#"(?i)(src\s*=\s*["'])((?:\.\./)*assets/[^"']+)(["'])"#) else {
        return html;
    };

    re.replace_all(&html, |caps: &regex::Captures| {
        let prefix = &caps[1];
        let raw_ref = &caps[2];
        let suffix = &caps[3];

        let mut asset_rel = raw_ref;
        while let Some(rest) = asset_rel.strip_prefix("../") {
            asset_rel = rest;
        }
        let full_path = base.join(asset_rel);
        if full_path.is_file() {
            if let Ok(bytes) = fs::read(&full_path) {
                let mime = images::mime_from_path(&full_path);
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                return format!("{}data:{};base64,{}{}", prefix, mime, b64, suffix);
            }
        }
        caps[0].to_string()
    })
    .to_string()
}

#[tauri::command]
fn write_text_file(dest_path: String, content: String) -> Result<String, String> {
    fs::write(&dest_path, content.as_bytes()).map_err(|e| format!("파일 저장 실패: {}", e))?;
    Ok(dest_path)
}

#[tauri::command]
async fn export_page_file(
    dest_path: String,
    page: ExportedPageRecord,
    format: String,
) -> Result<String, String> {
    let detail = export::record_to_detail(&page);
    let content = match format.as_str() {
        "md" => export::render_markdown_document(&detail),
        "html" => export::render_html_document(&detail),
        _ => return Err("지원하지 않는 형식입니다.".to_string()),
    };
    fs::write(&dest_path, content.as_bytes()).map_err(|e| format!("파일 저장 실패: {}", e))?;
    Ok(dest_path)
}

#[tauri::command]
async fn open_output_folder(state: State<'_, SharedState>) -> Result<(), String> {
    let path = state
        .read()
        .await
        .output_path
        .clone()
        .ok_or_else(|| "저장된 출력 폴더가 아직 없습니다.".to_string())?;

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("탐색기 실행 실패: {}", e))?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state: SharedState = Arc::new(RwLock::new(AppState::default()));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_env_config,
            test_connection,
            start_scrape,
            stop_scrape,
            get_scrape_status,
            get_pages,
            read_text_file,
            write_text_file,
            export_zip,
            export_page_file,
            inline_local_assets,
            open_output_folder,
        ])
        .run(tauri::generate_context!())
        .expect("Tauri 애플리케이션 실행 중 오류가 발생했습니다.");
}
