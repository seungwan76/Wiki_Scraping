use crate::export::{
    build_export_bundle, create_output_dir, sanitize_relative_path, save_page_files,
};
use crate::images::{
    download_image, extract_image_urls, relative_prefix_for_page, resolve_image_url,
    rewrite_image_urls,
};
use crate::models::{
    ExportedPageRecord, FailedPage, LogEntry, ScrapePhase, SharedState, TestConnectionResponse,
    WikiPageDetail, WikiPageSummary,
};
use anyhow::{anyhow, Context, Result};
use chrono::Local;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use url::Url;

const QUERY_LIST_PAGES: &str = r#"
query {
  pages {
    list(orderBy: PATH) {
      id
      path
      locale
      title
      description
      updatedAt
    }
  }
}
"#;

const QUERY_SINGLE_PAGE: &str = r#"
query ($id: Int!) {
  pages {
    single(id: $id) {
      id
      path
      locale
      title
      description
      content
      render
      contentType
      createdAt
      updatedAt
      tags { tag }
    }
  }
}
"#;

pub fn normalize_graphql_url(raw: &str) -> Result<(String, String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("대상 Wiki.js 서버 URL을 입력하세요."));
    }

    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{}", trimmed)
    };

    let parsed = Url::parse(&with_scheme).context("유효하지 않은 URL 형식입니다.")?;
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("URL에서 호스트명을 찾을 수 없습니다."))?;
    let host_label = match parsed.port() {
        Some(port) => format!("{}_{}", host, port),
        None => host.to_string(),
    };

    let mut base = with_scheme.trim_end_matches('/').to_string();
    if base.ends_with("/graphql") {
        base = base
            .trim_end_matches("/graphql")
            .trim_end_matches('/')
            .to_string();
    }
    let endpoint = format!("{}/graphql", base);

    Ok((base, endpoint, host_label))
}

pub fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return "(없음 / 공개 접근)".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "********".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{}****{}", head, tail)
}

fn build_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs.clamp(5, 180)))
        .build()
        .context("HTTP 클라이언트 생성 실패")
}

async fn push_log(state: &SharedState, level: &str, message: impl Into<String>) {
    let entry = LogEntry {
        time: Local::now().format("%H:%M:%S").to_string(),
        level: level.to_string(),
        message: message.into(),
    };
    let mut guard = state.write().await;
    guard.status.logs.push(entry);
    if guard.status.logs.len() > 1000 {
        let excess = guard.status.logs.len() - 1000;
        guard.status.logs.drain(0..excess);
    }
}

async fn graphql_request_with_retry(
    client: &Client,
    endpoint: &str,
    api_key: &str,
    query: &str,
    variables: Option<Value>,
    max_retries: usize,
) -> Result<(Value, StatusCode)> {
    let mut body = json!({ "query": query });
    if let Some(vars) = variables {
        body["variables"] = vars;
    }

    let mut last_err: Option<anyhow::Error> = None;

    for attempt in 0..=max_retries {
        let mut req = client.post(endpoint).header(CONTENT_TYPE, "application/json");
        let trimmed_key = api_key.trim();
        if !trimmed_key.is_empty() {
            req = req.header(AUTHORIZATION, format!("Bearer {}", trimmed_key));
        }

        match req.json(&body).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                    return Err(anyhow!(
                        "HTTP {} 인증/권한 오류가 발생했습니다. API Key 또는 권한을 확인하세요.",
                        status.as_u16()
                    ));
                }
                if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
                    let text = resp.text().await.unwrap_or_default();
                    last_err = Some(anyhow!("HTTP {} 서버 오류: {}", status.as_u16(), text));
                } else if !status.is_success() {
                    let text = resp.text().await.unwrap_or_default();
                    return Err(anyhow!("HTTP {} 요청 실패: {}", status.as_u16(), text));
                } else {
                    let json_val: Value = resp.json().await.context("GraphQL 응답 JSON 파싱 실패")?;
                    if let Some(errors) = json_val.get("errors").and_then(|e| e.as_array()) {
                        if !errors.is_empty() {
                            let msgs: Vec<String> = errors
                                .iter()
                                .filter_map(|e| e.get("message").and_then(|m| m.as_str()))
                                .map(|s| s.to_string())
                                .collect();
                            return Err(anyhow!("GraphQL 오류: {}", msgs.join(" | ")));
                        }
                    }
                    return Ok((json_val, status));
                }
            }
            Err(e) => {
                last_err = Some(anyhow!("네트워크 오류: {}", e));
            }
        }

        if attempt < max_retries {
            let backoff_ms = 500u64 * (1u64 << attempt);
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow!("알 수 없는 GraphQL 요청 오류")))
}

pub async fn test_connection(
    raw_url: &str,
    api_key: &str,
    timeout_secs: u64,
) -> TestConnectionResponse {
    let masked = mask_api_key(api_key);
    let (_base, endpoint, _host) = match normalize_graphql_url(raw_url) {
        Ok(v) => v,
        Err(e) => {
            return TestConnectionResponse {
                ok: false,
                endpoint: raw_url.trim().to_string(),
                api_key_masked: masked,
                total_pages: 0,
                status_code: None,
                message: e.to_string(),
            };
        }
    };

    let client = match build_client(timeout_secs) {
        Ok(c) => c,
        Err(e) => {
            return TestConnectionResponse {
                ok: false,
                endpoint,
                api_key_masked: masked,
                total_pages: 0,
                status_code: None,
                message: e.to_string(),
            };
        }
    };

    match graphql_request_with_retry(&client, &endpoint, api_key, QUERY_LIST_PAGES, None, 1).await {
        Ok((val, status)) => {
            let list_val = val
                .pointer("/data/pages/list")
                .cloned()
                .unwrap_or_else(|| Value::Array(vec![]));
            let pages: Vec<WikiPageSummary> = serde_json::from_value(list_val).unwrap_or_default();
            TestConnectionResponse {
                ok: true,
                endpoint,
                api_key_masked: masked,
                total_pages: pages.len(),
                status_code: Some(status.as_u16()),
                message: format!("연결 성공! 총 {}개의 페이지를 발견했습니다.", pages.len()),
            }
        }
        Err(e) => {
            let msg = e.to_string();
            let status_code = if msg.contains("HTTP 401") {
                Some(401)
            } else if msg.contains("HTTP 403") {
                Some(403)
            } else {
                None
            };
            TestConnectionResponse {
                ok: false,
                endpoint,
                api_key_masked: masked,
                total_pages: 0,
                status_code,
                message: msg,
            }
        }
    }
}

pub async fn run_scrape_job(
    state: SharedState,
    raw_url: String,
    api_key: String,
    delay_ms: u64,
    timeout_secs: u64,
) {
    let masked = mask_api_key(&api_key);
    let (base_url, endpoint, host_label) = match normalize_graphql_url(&raw_url) {
        Ok(v) => v,
        Err(e) => {
            let mut w = state.write().await;
            w.status.phase = ScrapePhase::Failed;
            w.status.error = Some(e.to_string());
            w.status.finished_at = Some(Local::now().to_rfc3339());
            drop(w);
            push_log(&state, "error", format!("URL 오류: {}", e)).await;
            return;
        }
    };

    let output_dir = match create_output_dir(&host_label) {
        Ok(d) => d,
        Err(e) => {
            let mut w = state.write().await;
            w.status.phase = ScrapePhase::Failed;
            w.status.error = Some(e.to_string());
            w.status.finished_at = Some(Local::now().to_rfc3339());
            drop(w);
            push_log(&state, "error", format!("출력 폴더 생성 실패: {}", e)).await;
            return;
        }
    };

    {
        let mut w = state.write().await;
        w.status.source_url = base_url.clone();
        w.status.api_key_masked = masked.clone();
        w.status.output_dir = Some(output_dir.to_string_lossy().to_string());
        w.output_path = Some(output_dir.clone());
    }

    push_log(
        &state,
        "info",
        format!("수집 시작: {} (API Key: {}, 지연: {}ms)", endpoint, masked, delay_ms),
    )
    .await;
    push_log(
        &state,
        "info",
        format!("로컬 저장 경로: {}", output_dir.to_string_lossy()),
    )
    .await;

    let client = match build_client(timeout_secs) {
        Ok(c) => c,
        Err(e) => {
            let mut w = state.write().await;
            w.status.phase = ScrapePhase::Failed;
            w.status.error = Some(e.to_string());
            w.status.finished_at = Some(Local::now().to_rfc3339());
            drop(w);
            push_log(&state, "error", e.to_string()).await;
            return;
        }
    };

    push_log(&state, "info", "페이지 목록 조회 중...").await;
    let summaries: Vec<WikiPageSummary> =
        match graphql_request_with_retry(&client, &endpoint, &api_key, QUERY_LIST_PAGES, None, 3).await
        {
            Ok((val, _)) => {
                let list_val = val
                    .pointer("/data/pages/list")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(vec![]));
                match serde_json::from_value(list_val) {
                    Ok(list) => list,
                    Err(e) => {
                        let mut w = state.write().await;
                        w.status.phase = ScrapePhase::Failed;
                        w.status.error = Some(format!("목록 파싱 실패: {}", e));
                        w.status.finished_at = Some(Local::now().to_rfc3339());
                        drop(w);
                        push_log(&state, "error", format!("목록 파싱 실패: {}", e)).await;
                        return;
                    }
                }
            }
            Err(e) => {
                let mut w = state.write().await;
                w.status.phase = ScrapePhase::Failed;
                w.status.error = Some(e.to_string());
                w.status.finished_at = Some(Local::now().to_rfc3339());
                drop(w);
                push_log(&state, "error", format!("목록 조회 실패: {}", e)).await;
                return;
            }
        };

    {
        let mut w = state.write().await;
        w.status.total = summaries.len();
    }
    push_log(
        &state,
        "success",
        format!("총 {}개 페이지 목록 확보 완료.", summaries.len()),
    )
    .await;

    let delay = Duration::from_millis(delay_ms.min(10_000));
    let mut url_cache: HashMap<String, String> = HashMap::new();
    let mut used_asset_paths: HashSet<String> = HashSet::new();

    for (idx, summary) in summaries.iter().enumerate() {
        if state.read().await.stop_requested {
            let mut w = state.write().await;
            w.status.phase = ScrapePhase::Stopped;
            w.status.current_page = None;
            w.status.finished_at = Some(Local::now().to_rfc3339());
            drop(w);
            push_log(&state, "warn", "사용자 요청으로 수집이 중지되었습니다.").await;
            return;
        }

        let label = format!("[{}/{}] {} ({})", idx + 1, summaries.len(), summary.title, summary.path);
        state.write().await.status.current_page = Some(label.clone());

        let vars = json!({ "id": summary.id });
        match graphql_request_with_retry(&client, &endpoint, &api_key, QUERY_SINGLE_PAGE, Some(vars), 3)
            .await
        {
            Ok((val, _)) => {
                let single_val = val.pointer("/data/pages/single").cloned();
                let parsed: Result<WikiPageDetail, _> = match single_val {
                    Some(v) if !v.is_null() => serde_json::from_value(v),
                    _ => Err(serde::de::Error::custom("single 응답이 비어 있습니다.")),
                };

                match parsed {
                    Ok(mut detail) => {
                        // 본문(MD + HTML) 내 이미지 추출 및 로컬 다운로드
                        let img_srcs = extract_image_urls(&detail.content, &detail.render);
                        if !img_srcs.is_empty() {
                            let mut src_to_asset: HashMap<String, String> = HashMap::new();
                            let mut dl_ok = 0usize;
                            let mut dl_fail = 0usize;

                            for raw_src in &img_srcs {
                                let Some(abs_url) =
                                    resolve_image_url(&base_url, &detail.path, raw_src)
                                else {
                                    continue;
                                };
                                let cache_key = abs_url.as_str().to_string();
                                if let Some(cached_rel) = url_cache.get(&cache_key) {
                                    src_to_asset.insert(raw_src.clone(), cached_rel.clone());
                                    continue;
                                }

                                match download_image(
                                    &client,
                                    &abs_url,
                                    &base_url,
                                    &api_key,
                                    &output_dir,
                                    &mut used_asset_paths,
                                )
                                .await
                                {
                                    Ok(asset_rel) => {
                                        url_cache.insert(cache_key, asset_rel.clone());
                                        src_to_asset.insert(raw_src.clone(), asset_rel);
                                        dl_ok += 1;
                                    }
                                    Err(e) => {
                                        dl_fail += 1;
                                        push_log(
                                            &state,
                                            "warn",
                                            format!("이미지 다운로드 실패 ({}): {}", abs_url, e),
                                        )
                                        .await;
                                    }
                                }
                            }

                            if dl_ok > 0 || dl_fail > 0 {
                                let mut w = state.write().await;
                                w.status.images_downloaded += dl_ok;
                                w.status.images_failed += dl_fail;
                            }

                            if !src_to_asset.is_empty() {
                                let md_rel = format!(
                                    "md/{}",
                                    sanitize_relative_path(&detail.path, detail.id, "md")
                                );
                                let html_rel = format!(
                                    "html/{}",
                                    sanitize_relative_path(&detail.path, detail.id, "html")
                                );
                                let md_prefix = relative_prefix_for_page(&md_rel);
                                let html_prefix = relative_prefix_for_page(&html_rel);

                                detail.content =
                                    rewrite_image_urls(&detail.content, &md_prefix, &src_to_asset);
                                detail.render =
                                    rewrite_image_urls(&detail.render, &html_prefix, &src_to_asset);
                            }
                        }

                        match save_page_files(&output_dir, &detail) {
                            Ok((md_file, html_file)) => {
                                let record = ExportedPageRecord {
                                    id: detail.id,
                                    path: detail.path,
                                    locale: detail.locale,
                                    title: detail.title,
                                    description: detail.description,
                                    content: detail.content,
                                    render: detail.render,
                                    content_type: detail.content_type,
                                    created_at: detail.created_at,
                                    updated_at: detail.updated_at,
                                    tags: detail.tags.into_iter().map(|t| t.tag).collect(),
                                    md_file,
                                    html_file,
                                };

                                let mut w = state.write().await;
                                let pos = w.pages.len();
                                w.page_index.insert(record.id, pos);
                                w.pages.push(record);
                                w.status.completed += 1;
                                drop(w);

                                push_log(&state, "info", format!("저장 완료: {}", label)).await;
                            }
                            Err(e) => {
                                let mut w = state.write().await;
                                w.status.failed_count += 1;
                                w.status.failed.push(FailedPage {
                                    id: summary.id,
                                    path: summary.path.clone(),
                                    title: summary.title.clone(),
                                    error: e.to_string(),
                                });
                                drop(w);
                                push_log(&state, "error", format!("파일 저장 실패 {}: {}", label, e)).await;
                            }
                        }
                    }
                    Err(e) => {
                        let mut w = state.write().await;
                        w.status.failed_count += 1;
                        w.status.failed.push(FailedPage {
                            id: summary.id,
                            path: summary.path.clone(),
                            title: summary.title.clone(),
                            error: format!("상세 파싱 실패: {}", e),
                        });
                        drop(w);
                        push_log(&state, "error", format!("상세 파싱 실패 {}: {}", label, e)).await;
                    }
                }
            }
            Err(e) => {
                let mut w = state.write().await;
                w.status.failed_count += 1;
                w.status.failed.push(FailedPage {
                    id: summary.id,
                    path: summary.path.clone(),
                    title: summary.title.clone(),
                    error: e.to_string(),
                });
                drop(w);
                push_log(&state, "error", format!("요청 실패 {}: {}", label, e)).await;
            }
        }

        if idx + 1 < summaries.len() && !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
    }

    let (completed, failed_count, img_ok, img_fail, pages_snapshot, output_str, source_url) = {
        let mut w = state.write().await;
        w.status.phase = ScrapePhase::Completed;
        w.status.current_page = None;
        w.status.finished_at = Some(Local::now().to_rfc3339());
        (
            w.status.completed,
            w.status.failed_count,
            w.status.images_downloaded,
            w.status.images_failed,
            w.pages.clone(),
            w.status.output_dir.clone().unwrap_or_default(),
            w.status.source_url.clone(),
        )
    };

    let bundle = build_export_bundle(&source_url, &output_str, failed_count, &pages_snapshot);
    if let Ok(json_text) = serde_json::to_string_pretty(&bundle) {
        let _ = std::fs::write(output_dir.join("wiki_data.json"), json_text.as_bytes());
        let js_text = format!("window.WIKI_DATA = {};\n", json_text);
        let _ = std::fs::write(output_dir.join("wiki_data.js"), js_text.as_bytes());
    }

    push_log(
        &state,
        "success",
        format!(
            "수집 완료! 페이지 {}개 (실패 {}개), 이미지 {}개 (실패 {}개) — 경로: {}",
            completed, failed_count, img_ok, img_fail, output_str
        ),
    )
    .await;
}
