use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize)]
pub struct TestConnectionResponse {
    pub ok: bool,
    pub endpoint: String,
    pub api_key_masked: String,
    pub total_pages: usize,
    pub status_code: Option<u16>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiPageSummary {
    pub id: i64,
    pub path: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiTag {
    pub tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiPageDetail {
    pub id: i64,
    pub path: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub render: String,
    #[serde(default, rename = "contentType")]
    pub content_type: String,
    #[serde(default, rename = "createdAt")]
    pub created_at: String,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
    #[serde(default)]
    pub tags: Vec<WikiTag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedPageRecord {
    pub id: i64,
    pub path: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub render: String,
    #[serde(default, rename = "contentType")]
    pub content_type: String,
    #[serde(default, rename = "createdAt")]
    pub created_at: String,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub md_file: String,
    #[serde(default)]
    pub html_file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FailedPage {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScrapePhase {
    Idle,
    Running,
    Stopping,
    Completed,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScrapeStatusResponse {
    pub phase: ScrapePhase,
    pub source_url: String,
    pub api_key_masked: String,
    pub output_dir: Option<String>,
    pub total: usize,
    pub completed: usize,
    pub failed_count: usize,
    pub images_downloaded: usize,
    pub images_failed: usize,
    pub current_page: Option<String>,
    pub failed: Vec<FailedPage>,
    pub logs: Vec<LogEntry>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportMeta {
    pub source_url: String,
    pub exported_at: String,
    pub total_pages: usize,
    pub failed_count: usize,
    pub output_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WikiExportBundle {
    pub meta: ExportMeta,
    pub pages: Vec<ExportedPageRecord>,
}

pub struct AppState {
    pub status: ScrapeStatusResponse,
    pub pages: Vec<ExportedPageRecord>,
    pub page_index: HashMap<i64, usize>,
    pub stop_requested: bool,
    pub output_path: Option<PathBuf>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            status: ScrapeStatusResponse {
                phase: ScrapePhase::Idle,
                source_url: String::new(),
                api_key_masked: "(없음 / 공개 접근)".to_string(),
                output_dir: None,
                total: 0,
                completed: 0,
                failed_count: 0,
                images_downloaded: 0,
                images_failed: 0,
                current_page: None,
                failed: Vec::new(),
                logs: Vec::new(),
                started_at: None,
                finished_at: None,
                error: None,
            },
            pages: Vec::new(),
            page_index: HashMap::new(),
            stop_requested: false,
            output_path: None,
        }
    }
}

pub type SharedState = Arc<RwLock<AppState>>;
