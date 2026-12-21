use crate::models::{ExportMeta, ExportedPageRecord, WikiExportBundle, WikiPageDetail, WikiTag};
use anyhow::{Context, Result};
use chrono::Local;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub fn sanitize_relative_path(raw_path: &str, id: i64, ext: &str) -> String {
    let trimmed = raw_path.trim().trim_matches('/');
    let mut parts: Vec<String> = Vec::new();

    for comp in Path::new(trimmed).components() {
        if let Component::Normal(seg) = comp {
            let s = seg.to_string_lossy();
            let cleaned: String = s
                .chars()
                .map(|c| match c {
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                    c if c.is_control() => '_',
                    other => other,
                })
                .collect();
            let cleaned = cleaned.trim_end_matches(&['.', ' '][..]).trim().to_string();
            if !cleaned.is_empty() && cleaned != "." && cleaned != ".." {
                parts.push(cleaned);
            }
        }
    }

    if parts.is_empty() {
        parts.push(format!("page_{}", id));
    }

    format!("{}.{}", parts.join("/"), ext)
}

fn yaml_escape(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "")
        .replace('\n', "\\n");
    format!("\"{}\"", escaped)
}

pub fn render_markdown_document(detail: &WikiPageDetail) -> String {
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("id: {}\n", detail.id));
    out.push_str(&format!("title: {}\n", yaml_escape(&detail.title)));
    out.push_str(&format!("path: {}\n", yaml_escape(&detail.path)));
    if !detail.locale.is_empty() {
        out.push_str(&format!("locale: {}\n", yaml_escape(&detail.locale)));
    }
    if !detail.description.is_empty() {
        out.push_str(&format!(
            "description: {}\n",
            yaml_escape(&detail.description)
        ));
    }
    if !detail.content_type.is_empty() {
        out.push_str(&format!(
            "contentType: {}\n",
            yaml_escape(&detail.content_type)
        ));
    }
    if !detail.created_at.is_empty() {
        out.push_str(&format!("createdAt: {}\n", yaml_escape(&detail.created_at)));
    }
    if !detail.updated_at.is_empty() {
        out.push_str(&format!("updatedAt: {}\n", yaml_escape(&detail.updated_at)));
    }
    if detail.tags.is_empty() {
        out.push_str("tags: []\n");
    } else {
        out.push_str("tags:\n");
        for t in &detail.tags {
            if !t.tag.trim().is_empty() {
                out.push_str(&format!("  - {}\n", yaml_escape(t.tag.trim())));
            }
        }
    }
    out.push_str("---\n\n");
    out.push_str(&detail.content);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn render_html_document(detail: &WikiPageDetail) -> String {
    let title = if detail.title.trim().is_empty() {
        &detail.path
    } else {
        &detail.title
    };

    let body_content = if !detail.render.trim().is_empty() {
        detail.render.clone()
    } else {
        format!("<pre><code>{}</code></pre>", html_escape(&detail.content))
    };

    let tags_html = if detail.tags.is_empty() {
        String::new()
    } else {
        let badges: Vec<String> = detail
            .tags
            .iter()
            .filter(|t| !t.tag.trim().is_empty())
            .map(|t| format!("<span class=\"tag\">{}</span>", html_escape(t.tag.trim())))
            .collect();
        format!("<div class=\"tags\">{}</div>", badges.join(" "))
    };

    let desc_html = if detail.description.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"description\">{}</p>",
            html_escape(detail.description.trim())
        )
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{title}</title>
  <style>
    :root {{ --bg: #f8fafc; --surface: #ffffff; --text: #0f172a; --muted: #64748b; --border: #e2e8f0; --accent: #2563eb; }}
    * {{ box-sizing: border-box; }}
    body {{ margin: 0; padding: 24px 16px; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Malgun Gothic", sans-serif; background: var(--bg); color: var(--text); line-height: 1.7; }}
    article {{ max-width: 960px; margin: 0 auto; background: var(--surface); border: 1px solid var(--border); border-radius: 12px; padding: 32px; }}
    header.page-meta {{ border-bottom: 1px solid var(--border); padding-bottom: 16px; margin-bottom: 24px; }}
    header.page-meta h1 {{ margin: 0 0 8px 0; font-size: 1.85rem; }}
    .meta-row {{ font-size: 0.875rem; color: var(--muted); display: flex; flex-wrap: wrap; gap: 12px; }}
    .description {{ margin: 10px 0 0 0; color: var(--muted); }}
    .tags {{ margin-top: 10px; display: flex; flex-wrap: wrap; gap: 6px; }}
    .tag {{ background: rgba(37, 99, 235, 0.12); color: var(--accent); padding: 2px 10px; border-radius: 999px; font-size: 0.8rem; font-weight: 500; }}
    .wiki-content img {{ max-width: 100%; height: auto; border-radius: 6px; }}
    .wiki-content pre {{ background: #0f172a; color: #e2e8f0; padding: 14px 16px; border-radius: 8px; overflow-x: auto; }}
    .wiki-content code {{ font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.9em; }}
    .wiki-content table {{ width: 100%; border-collapse: collapse; margin: 16px 0; display: block; overflow-x: auto; }}
    .wiki-content th, .wiki-content td {{ border: 1px solid var(--border); padding: 8px 12px; text-align: left; }}
    .wiki-content blockquote {{ margin: 16px 0; padding: 8px 16px; border-left: 4px solid var(--accent); background: rgba(37, 99, 235, 0.06); color: var(--muted); }}
  </style>
</head>
<body>
  <article>
    <header class="page-meta">
      <h1>{title}</h1>
      <div class="meta-row">
        <span><strong>ID:</strong> {id}</span>
        <span><strong>Path:</strong> {path}</span>
        <span><strong>Locale:</strong> {locale}</span>
        <span><strong>Updated:</strong> {updated}</span>
      </div>
      {desc_html}
      {tags_html}
    </header>
    <main class="wiki-content">
      {body_content}
    </main>
  </article>
</body>
</html>
"#,
        lang = if detail.locale.is_empty() {
            "ko"
        } else {
            &html_escape(&detail.locale)
        },
        title = html_escape(title),
        id = detail.id,
        path = html_escape(&detail.path),
        locale = html_escape(if detail.locale.is_empty() { "-" } else { &detail.locale }),
        updated = html_escape(if detail.updated_at.is_empty() { "-" } else { &detail.updated_at }),
        desc_html = desc_html,
        tags_html = tags_html,
        body_content = body_content,
    )
}

pub fn create_output_dir(host: &str) -> Result<PathBuf> {
    let safe_host: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' })
        .collect();
    let timestamp = Local::now().format("%Y%m%d_%H%M%S");
    let dir = PathBuf::from("exported_wiki").join(format!("{}_{}", safe_host, timestamp));
    fs::create_dir_all(dir.join("md")).context("md 디렉토리 생성 실패")?;
    fs::create_dir_all(dir.join("html")).context("html 디렉토리 생성 실패")?;
    Ok(dir)
}

pub fn save_page_files(output_dir: &Path, detail: &WikiPageDetail) -> Result<(String, String)> {
    let md_rel = sanitize_relative_path(&detail.path, detail.id, "md");
    let html_rel = sanitize_relative_path(&detail.path, detail.id, "html");

    let md_full = output_dir.join("md").join(&md_rel);
    let html_full = output_dir.join("html").join(&html_rel);

    if let Some(parent) = md_full.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(parent) = html_full.parent() {
        fs::create_dir_all(parent)?;
    }

    fs::write(&md_full, render_markdown_document(detail).as_bytes())?;
    fs::write(&html_full, render_html_document(detail).as_bytes())?;

    Ok((format!("md/{}", md_rel), format!("html/{}", html_rel)))
}

pub fn record_to_detail(p: &ExportedPageRecord) -> WikiPageDetail {
    WikiPageDetail {
        id: p.id,
        path: p.path.clone(),
        locale: p.locale.clone(),
        title: p.title.clone(),
        description: p.description.clone(),
        content: p.content.clone(),
        render: p.render.clone(),
        content_type: p.content_type.clone(),
        created_at: p.created_at.clone(),
        updated_at: p.updated_at.clone(),
        tags: p.tags.iter().map(|t| WikiTag { tag: t.clone() }).collect(),
    }
}

pub fn build_export_bundle(
    source_url: &str,
    output_dir: &str,
    failed_count: usize,
    pages: &[ExportedPageRecord],
) -> WikiExportBundle {
    WikiExportBundle {
        meta: ExportMeta {
            source_url: source_url.to_string(),
            exported_at: Local::now().to_rfc3339(),
            total_pages: pages.len(),
            failed_count,
            output_dir: output_dir.to_string(),
        },
        pages: pages.to_vec(),
    }
}

pub fn build_zip_bytes(
    pages: &[ExportedPageRecord],
    bundle: &WikiExportBundle,
    output_dir: Option<&Path>,
) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for p in pages {
            let detail = record_to_detail(p);
            let md_name = if p.md_file.is_empty() {
                format!("md/{}", sanitize_relative_path(&p.path, p.id, "md"))
            } else {
                p.md_file.clone()
            };
            let html_name = if p.html_file.is_empty() {
                format!("html/{}", sanitize_relative_path(&p.path, p.id, "html"))
            } else {
                p.html_file.clone()
            };

            zip.start_file(&md_name, options)?;
            zip.write_all(render_markdown_document(&detail).as_bytes())?;

            zip.start_file(&html_name, options)?;
            zip.write_all(render_html_document(&detail).as_bytes())?;
        }

        // 다운로드된 assets/ 이미지 파일 전체 포함
        if let Some(root) = output_dir {
            let assets_dir = root.join("assets");
            if assets_dir.is_dir() {
                add_dir_to_zip(&mut zip, root, &assets_dir, options)?;
            }
        }

        let json_text = serde_json::to_string_pretty(bundle)?;
        zip.start_file("wiki_data.json", options)?;
        zip.write_all(json_text.as_bytes())?;

        let js_text = format!("window.WIKI_DATA = {};\n", json_text);
        zip.start_file("wiki_data.js", options)?;
        zip.write_all(js_text.as_bytes())?;

        zip.finish()?;
    }
    Ok(cursor.into_inner())
}

fn add_dir_to_zip(
    zip: &mut ZipWriter<&mut Cursor<Vec<u8>>>,
    root: &Path,
    dir: &Path,
    options: SimpleFileOptions,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            add_dir_to_zip(zip, root, &path, options)?;
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_name = rel.to_string_lossy().replace('\\', "/");
                zip.start_file(rel_name, options)?;
                let data = fs::read(&path)?;
                zip.write_all(&data)?;
            }
        }
    }
    Ok(())
}
