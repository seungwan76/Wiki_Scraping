use anyhow::{anyhow, Result};
use regex::Regex;
use reqwest::header::AUTHORIZATION;
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path};
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

fn html_img_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<img\b[^>]*?\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'=<>`]+))"#)
            .expect("valid html img regex")
    })
}

fn md_img_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"!\[[^\]]*\]\(\s*(?:<([^>]+)>|([^\s\)]+))(?:\s+(?:"[^"]*"|'[^']*'))?\s*\)"#)
            .expect("valid md img regex")
    })
}

fn should_skip_url(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with('#')
        || lower.starts_with("javascript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("assets/")
        || lower.starts_with("../assets/")
}

/// HTML과 Markdown 본문에서 중복 제거된 이미지 URL 목록 추출
pub fn extract_image_urls(markdown: &str, html: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();

    for cap in html_img_regex().captures_iter(html) {
        let raw = cap
            .get(1)
            .or_else(|| cap.get(2))
            .or_else(|| cap.get(3))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        let decoded = html_unescape_amp(raw);
        if !should_skip_url(&decoded) && seen.insert(decoded.clone()) {
            out.push(decoded);
        }
    }

    for cap in md_img_regex().captures_iter(markdown) {
        let raw = cap
            .get(1)
            .or_else(|| cap.get(2))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if !should_skip_url(raw) && seen.insert(raw.to_string()) {
            out.push(raw.to_string());
        }
    }

    out
}

fn html_unescape_amp(s: &str) -> String {
    s.replace("&amp;", "&")
}

/// 원본 이미지 src를 절대 HTTP(S) URL로 해석
pub fn resolve_image_url(base_url: &str, page_path: &str, raw_src: &str) -> Option<Url> {
    let trimmed = raw_src.trim();
    if should_skip_url(trimmed) {
        return None;
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Url::parse(trimmed).ok();
    }

    let base = Url::parse(base_url).ok()?;
    if trimmed.starts_with("//") {
        let with_scheme = format!("{}:{}", base.scheme(), trimmed);
        return Url::parse(&with_scheme).ok();
    }

    if trimmed.starts_with('/') {
        return base.join(trimmed).ok();
    }

    // 페이지 경로 기준 상대 경로
    let page_dir = match page_path.trim().trim_matches('/').rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => format!("/{}/", dir),
        _ => "/".to_string(),
    };
    let page_base = base.join(&page_dir).ok()?;
    page_base.join(trimmed).ok()
}

fn ext_from_content_type(ct: &str) -> Option<&'static str> {
    let mime = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match mime.as_str() {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/svg+xml" => Some("svg"),
        "image/bmp" => Some("bmp"),
        "image/x-icon" | "image/vnd.microsoft.icon" => Some("ico"),
        "image/avif" => Some("avif"),
        "image/tiff" => Some("tiff"),
        _ => None,
    }
}

fn sanitize_segment(seg: &str) -> String {
    let cleaned: String = seg
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();
    cleaned.trim_end_matches(&['.', ' '][..]).trim().to_string()
}

/// 다운로드 URL을 `assets/...` 아래 안전한 로컬 상대 경로로 변환
pub fn build_asset_rel_path(
    url: &Url,
    same_origin: bool,
    content_type: Option<&str>,
    used_paths: &mut HashSet<String>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !same_origin {
        if let Some(host) = url.host_str() {
            parts.push("external".to_string());
            parts.push(sanitize_segment(host));
        }
    }

    let decoded_path = percent_decode(url.path());
    for comp in Path::new(decoded_path.trim_matches('/')).components() {
        if let Component::Normal(seg) = comp {
            let s = sanitize_segment(&seg.to_string_lossy());
            if !s.is_empty() && s != "." && s != ".." {
                parts.push(s);
            }
        }
    }

    if parts.is_empty() {
        parts.push("image".to_string());
    }

    // 확장자가 없으면 Content-Type 기반 부여
    if let Some(last) = parts.last_mut() {
        let has_ext = Path::new(last.as_str())
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| !e.is_empty() && e.len() <= 5)
            .unwrap_or(false);
        if !has_ext {
            if let Some(ext) = content_type.and_then(ext_from_content_type) {
                last.push('.');
                last.push_str(ext);
            }
        }
    }

    let mut rel = format!("assets/{}", parts.join("/"));
    if used_paths.contains(&rel) {
        // query가 다르거나 이름 충돌 시 고유 suffix 추가
        let hash = simple_hash(url.as_str());
        let p = Path::new(&rel);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        let parent = p
            .parent()
            .map(|par| par.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| "assets".to_string());
        rel = if ext.is_empty() {
            format!("{}/{}_{:08x}", parent, stem, hash)
        } else {
            format!("{}/{}_{:08x}.{}", parent, stem, hash, ext)
        };
    }

    used_paths.insert(rel.clone());
    rel
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn simple_hash(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

/// `md/<dir>/page.md` 또는 `html/<dir>/page.html` 기준에서 `assets/...` 로 향하는 상대 경로 계산
pub fn relative_prefix_for_page(doc_rel_file: &str) -> String {
    let normalized = doc_rel_file.replace('\\', "/");
    let slash_count = normalized.chars().filter(|&c| c == '/').count();
    "../".repeat(slash_count)
}

/// HTML과 Markdown 내의 원본 이미지 URL을 로컬 상대 경로로 치환
pub fn rewrite_image_urls(
    text: &str,
    prefix: &str,
    url_to_asset: &HashMap<String, String>,
) -> String {
    let mut out = text.to_string();
    // 긴 URL부터 치환하여 부분 문자열 충돌 방지
    let mut pairs: Vec<(&String, &String)> = url_to_asset.iter().collect();
    pairs.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

    for (orig, asset_rel) in pairs {
        let local_ref = format!("{}{}", prefix, asset_rel);
        out = out.replace(orig.as_str(), &local_ref);
        let orig_amp = orig.replace('&', "&amp;");
        if orig_amp != *orig {
            out = out.replace(&orig_amp, &local_ref);
        }
    }
    out
}

/// 이미지 단일 다운로드 (최대 2회 재시도, 동일 Origin 시 Bearer 토큰 포함)
pub async fn download_image(
    client: &Client,
    url: &Url,
    base_url: &str,
    api_key: &str,
    output_dir: &Path,
    used_paths: &mut HashSet<String>,
) -> Result<String> {
    let same_origin = Url::parse(base_url)
        .ok()
        .map(|b| b.scheme() == url.scheme() && b.host_str() == url.host_str() && b.port_or_known_default() == url.port_or_known_default())
        .unwrap_or(false);

    let mut last_err: Option<anyhow::Error> = None;

    for attempt in 0..=2usize {
        let mut req = client.get(url.as_str());
        if same_origin {
            let trimmed_key = api_key.trim();
            if !trimmed_key.is_empty() {
                req = req.header(AUTHORIZATION, format!("Bearer {}", trimmed_key));
            }
        }

        match req.send().await {
            Ok(resp) => {
                if !resp.status().is_success() {
                    let code = resp.status().as_u16();
                    if code == 404 || code == 401 || code == 403 {
                        return Err(anyhow!("HTTP {} 이미지 응답 오류", code));
                    }
                    last_err = Some(anyhow!("HTTP {} 이미지 응답 오류", code));
                } else {
                    let ct = resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string());
                    let bytes = resp.bytes().await?;
                    if bytes.is_empty() {
                        return Err(anyhow!("빈 이미지 응답"));
                    }

                    let rel = build_asset_rel_path(url, same_origin, ct.as_deref(), used_paths);
                    let full = output_dir.join(&rel);
                    if let Some(parent) = full.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&full, &bytes)?;
                    return Ok(rel);
                }
            }
            Err(e) => {
                last_err = Some(anyhow!("이미지 네트워크 오류: {}", e));
            }
        }

        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(400 * (1u64 << attempt))).await;
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow!("알 수 없는 이미지 다운로드 오류")))
}

pub fn mime_from_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("bmp") => "image/bmp",
        Some("ico") => "image/x-icon",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    }
}
