import type { ExportedPageRecord, WikiExportBundle } from "../types";

export function escapeHtml(s: string): string {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function yamlEscape(v: string): string {
  return (
    '"' +
    String(v ?? "")
      .replace(/\\/g, "\\\\")
      .replace(/"/g, '\\"')
      .replace(/\r/g, "")
      .replace(/\n/g, "\\n") +
    '"'
  );
}

export function buildMarkdownDoc(p: ExportedPageRecord): string {
  const lines: string[] = [
    "---",
    `id: ${p.id}`,
    `title: ${yamlEscape(p.title)}`,
    `path: ${yamlEscape(p.path)}`,
    `locale: ${yamlEscape(p.locale)}`,
    `updatedAt: ${yamlEscape(p.updatedAt)}`,
  ];
  if (!p.tags.length) {
    lines.push("tags: []");
  } else {
    lines.push("tags:");
    for (const t of p.tags) {
      lines.push(`  - ${yamlEscape(t)}`);
    }
  }
  lines.push("---", "", p.content || "");
  return lines.join("\n");
}

export function buildHtmlDoc(p: ExportedPageRecord): string {
  const title = escapeHtml(p.title || p.path || "Wiki Page");
  const body = p.render?.trim()
    ? p.render
    : `<pre><code>${escapeHtml(p.content || "")}</code></pre>`;
  const tagsHtml = p.tags.length
    ? `<div class="tags">${p.tags.map((t) => `<span class="tag">#${escapeHtml(t)}</span>`).join("")}</div>`
    : "";

  return `<!DOCTYPE html>
<html lang="${escapeHtml(p.locale || "ko")}">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>${title}</title>
<style>
  body { margin: 0; padding: 24px; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Malgun Gothic", sans-serif; line-height: 1.7; color: #0f172a; background: #ffffff; }
  img { max-width: 100%; height: auto; border-radius: 6px; }
  pre { background: #0f172a; color: #e2e8f0; padding: 14px; border-radius: 8px; overflow-x: auto; }
  code { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.9em; }
  :not(pre) > code { background: #e2e8f0; padding: 2px 6px; border-radius: 4px; }
  table { border-collapse: collapse; width: 100%; margin: 14px 0; display: block; overflow-x: auto; }
  th, td { border: 1px solid #cbd5e1; padding: 8px 12px; text-align: left; }
  blockquote { margin: 12px 0; padding: 8px 14px; border-left: 4px solid #2563eb; background: #eff6ff; color: #334155; }
  a { color: #2563eb; }
  .tags { margin-bottom: 14px; display: flex; flex-wrap: wrap; gap: 6px; }
  .tag { background: #dbeafe; color: #1d4ed8; padding: 2px 10px; border-radius: 999px; font-size: 12px; font-weight: 600; }
</style>
</head>
<body>
${tagsHtml}
${body}
</body>
</html>`;
}

export function safeFilename(rawPath: string, ext: string): string {
  const base =
    String(rawPath || "page")
      .replace(/[\/\\:*?"<>|]/g, "_")
      .replace(/^_+|_+$/g, "") || "page";
  return `${base}.${ext}`;
}

export function normalizePages(rawPages: unknown[]): ExportedPageRecord[] {
  return rawPages.map((item, idx) => {
    const p = (item ?? {}) as Record<string, unknown>;
    const rawTags = Array.isArray(p.tags) ? p.tags : [];
    const tags = rawTags
      .map((t) => {
        if (typeof t === "string") return t;
        if (t && typeof t === "object" && "tag" in t) {
          return String((t as { tag?: unknown }).tag ?? "");
        }
        return "";
      })
      .filter(Boolean);

    return {
      id: typeof p.id === "number" ? p.id : idx + 1,
      path: String(p.path ?? `page_${idx + 1}`),
      locale: String(p.locale ?? ""),
      title: String(p.title ?? p.path ?? `Page ${idx + 1}`),
      description: String(p.description ?? ""),
      content: String(p.content ?? ""),
      render: String(p.render ?? ""),
      contentType: String(p.contentType ?? ""),
      createdAt: String(p.createdAt ?? ""),
      updatedAt: String(p.updatedAt ?? ""),
      tags,
      md_file: String(p.md_file ?? ""),
      html_file: String(p.html_file ?? ""),
    };
  });
}

/**
 * .json 및 .js (window.WIKI_DATA = ..., const data = ..., export default ...) 통합 파서
 */
export function parseWikiDataText(rawText: string): WikiExportBundle {
  let text = String(rawText ?? "").replace(/^\uFEFF/, "").trim();
  if (!text) {
    throw new Error("파일 내용이 비어 있습니다.");
  }

  const patterns = [
    /^(?:window|globalThis|self)\.[\w$]+\s*=\s*/i,
    /^(?:export\s+default)\s+/i,
    /^(?:export\s+)?(?:const|let|var)\s+[\w$]+\s*=\s*/i,
  ];
  for (const re of patterns) {
    if (re.test(text)) {
      text = text.replace(re, "").trim();
      break;
    }
  }
  text = text.replace(/;\s*$/, "").trim();

  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch (err) {
    const objStart = text.indexOf("{");
    const arrStart = text.indexOf("[");
    const start =
      objStart >= 0 && (arrStart < 0 || objStart < arrStart) ? objStart : arrStart;
    const end = start === objStart ? text.lastIndexOf("}") : text.lastIndexOf("]");
    if (start >= 0 && end > start) {
      parsed = JSON.parse(text.slice(start, end + 1));
    } else {
      throw new Error(`JSON 파싱 실패: ${err instanceof Error ? err.message : String(err)}`);
    }
  }

  if (Array.isArray(parsed)) {
    return { meta: { total_pages: parsed.length }, pages: normalizePages(parsed) };
  }
  if (parsed && typeof parsed === "object") {
    const obj = parsed as Record<string, unknown>;
    if (Array.isArray(obj.pages)) {
      return {
        meta: (obj.meta as WikiExportBundle["meta"]) ?? { total_pages: obj.pages.length },
        pages: normalizePages(obj.pages),
      };
    }
    if (obj.data && typeof obj.data === "object") {
      const inner = obj.data as Record<string, unknown>;
      if (Array.isArray(inner.pages)) {
        return {
          meta: (obj.meta as WikiExportBundle["meta"]) ?? { total_pages: inner.pages.length },
          pages: normalizePages(inner.pages),
        };
      }
    }
  }

  throw new Error("유효한 Wiki 페이지 목록(pages)을 찾을 수 없습니다.");
}
