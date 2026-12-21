import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  Archive,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Code2,
  Download,
  Eye,
  EyeOff,
  FileCode2,
  FileJson,
  FileText,
  FolderOpen,
  Globe,
  Loader2,
  Play,
  RotateCcw,
  Search,
  Square,
  Upload,
  XCircle,
} from "lucide-react";
import type {
  EnvConfigResponse,
  ExportedPageRecord,
  LogEntry,
  ScrapeStatusResponse,
  TestConnectionResponse,
  WikiExportBundle,
} from "./types";
import {
  buildHtmlDoc,
  buildMarkdownDoc,
  parseWikiDataText,
  safeFilename,
} from "./utils/wikiData";

const STORAGE_KEY = "wikijs_scraper_desktop_conn_v1";

const PHASE_LABEL: Record<string, { label: string; cls: string }> = {
  idle: { label: "대기 중", cls: "bg-slate-800 text-slate-300 border-slate-700" },
  running: { label: "수집 중", cls: "bg-blue-500/15 text-blue-300 border-blue-500/40" },
  stopping: { label: "중지 중", cls: "bg-amber-500/15 text-amber-300 border-amber-500/40" },
  completed: { label: "완료", cls: "bg-emerald-500/15 text-emerald-300 border-emerald-500/40" },
  stopped: { label: "중지됨", cls: "bg-amber-500/15 text-amber-300 border-amber-500/40" },
  failed: { label: "실패", cls: "bg-rose-500/15 text-rose-300 border-rose-500/40" },
};

export default function App() {
  // Connection settings
  const [serverUrl, setServerUrl] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [delayMs, setDelayMs] = useState(200);
  const [showKey, setShowKey] = useState(false);
  const [rememberConn, setRememberConn] = useState(false);
  const [envInfo, setEnvInfo] = useState<{
    found: boolean;
    masked: string;
    path: string | null;
  }>({ found: false, masked: "", path: null });
  const [connFeedback, setConnFeedback] = useState<{
    ok: boolean | null;
    text: string;
  }>({ ok: null, text: "서버 URL과 API Key를 입력한 뒤 [연결 테스트]를 실행하세요." });
  const [testingConn, setTestingConn] = useState(false);

  // Scraper state
  const [deckOpen, setDeckOpen] = useState(true);
  const [status, setStatus] = useState<ScrapeStatusResponse>({
    phase: "idle",
    source_url: "",
    api_key_masked: "(없음 / 공개 접근)",
    output_dir: null,
    total: 0,
    completed: 0,
    failed_count: 0,
    images_downloaded: 0,
    images_failed: 0,
    current_page: null,
    failed: [],
    logs: [],
    started_at: null,
    finished_at: null,
    error: null,
  });
  const [localLogs, setLocalLogs] = useState<LogEntry[]>([]);

  // Explorer state
  const [pages, setPages] = useState<ExportedPageRecord[]>([]);
  const [sourceLabel, setSourceLabel] = useState("");
  const [assetBaseDir, setAssetBaseDir] = useState<string>("");
  const [inlinedHtml, setInlinedHtml] = useState<string>("");
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [activeTab, setActiveTab] = useState<"html" | "md">("html");
  const [dragging, setDragging] = useState(false);
  const logEndRef = useRef<HTMLDivElement>(null);
  const lastFetchedCountRef = useRef(0);

  const pushLocalLog = useCallback((level: LogEntry["level"], message: string) => {
    const time = new Date().toTimeString().slice(0, 8);
    setLocalLogs((prev) => [...prev.slice(-300), { time, level, message }]);
  }, []);

  // Load saved connection settings and auto-detect .env WIKI_API_KEY
  useEffect(() => {
    let savedKey = "";
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw) as { url?: string; apiKey?: string; delayMs?: number };
        setServerUrl(parsed.url ?? "");
        savedKey = parsed.apiKey ?? "";
        if (savedKey) setApiKey(savedKey);
        setDelayMs(typeof parsed.delayMs === "number" ? parsed.delayMs : 200);
        setRememberConn(true);
      }
    } catch {
      // ignore storage errors
    }

    invoke<EnvConfigResponse>("get_env_config")
      .then((env) => {
        if (env.found && env.api_key) {
          setEnvInfo({ found: true, masked: env.api_key_masked, path: env.source_path });
          setStatus((prev) => ({ ...prev, api_key_masked: env.api_key_masked }));
          setApiKey((prev) => prev || env.api_key);
          pushLocalLog(
            "success",
            `.env에서 WIKI_API_KEY 자동 로드됨 (${env.api_key_masked})`
          );
        }
      })
      .catch(() => {
        // ignore if unavailable
      });
  }, [pushLocalLog]);

  const persistIfNeeded = useCallback(
    (nextRemember = rememberConn, nextUrl = serverUrl, nextKey = apiKey, nextDelay = delayMs) => {
      try {
        if (nextRemember) {
          localStorage.setItem(
            STORAGE_KEY,
            JSON.stringify({
              url: nextUrl.trim(),
              // .env에서 로드된 키는 보안상 localStorage에 중복 저장하지 않음
              apiKey: envInfo.found ? "" : nextKey,
              delayMs: nextDelay,
            })
          );
        } else {
          localStorage.removeItem(STORAGE_KEY);
        }
      } catch {
        // ignore
      }
    },
    [rememberConn, serverUrl, apiKey, delayMs, envInfo.found]
  );

  // Poll scrape status when running
  const refreshStatus = useCallback(async () => {
    try {
      const st = await invoke<ScrapeStatusResponse>("get_scrape_status");
      setStatus(st);
      if (
        st.completed > 0 &&
        (st.completed !== lastFetchedCountRef.current || st.phase === "completed")
      ) {
        const bundle = await invoke<WikiExportBundle>("get_pages");
        if (bundle.pages.length > 0) {
          lastFetchedCountRef.current = bundle.pages.length;
          setPages(bundle.pages);
          setSourceLabel(st.source_url || "수집 결과");
          setSelectedId((prev) =>
            prev !== null && bundle.pages.some((p) => p.id === prev)
              ? prev
              : bundle.pages[0].id
          );
        }
      }
    } catch {
      // ignore transient error
    }
  }, []);

  useEffect(() => {
    refreshStatus();
  }, [refreshStatus]);

  useEffect(() => {
    const running = status.phase === "running" || status.phase === "stopping";
    if (!running) return;
    const timer = window.setInterval(refreshStatus, 800);
    return () => window.clearInterval(timer);
  }, [status.phase, refreshStatus]);

  const combinedLogs = useMemo(() => {
    return status.logs.length > 0 ? status.logs : localLogs;
  }, [status.logs, localLogs]);

  useEffect(() => {
    logEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [combinedLogs]);

  // Filtered & grouped pages
  const filteredPages = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return pages;
    return pages.filter(
      (p) =>
        p.title.toLowerCase().includes(q) ||
        p.path.toLowerCase().includes(q) ||
        p.content.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q)
    );
  }, [pages, search]);

  const groupedPages = useMemo(() => {
    const map = new Map<string, ExportedPageRecord[]>();
    for (const p of filteredPages) {
      const segs = p.path.replace(/^\/+/, "").split("/");
      const grp = segs.length > 1 ? segs[0] : "(루트)";
      const arr = map.get(grp) ?? [];
      arr.push(p);
      map.set(grp, arr);
    }
    return Array.from(map.entries());
  }, [filteredPages]);

  const selectedPage = useMemo(
    () => pages.find((p) => p.id === selectedId) ?? null,
    [pages, selectedId]
  );

  // Resolve downloaded local assets (../assets/...) to data URLs inside the iframe preview
  useEffect(() => {
    if (!selectedPage || activeTab !== "html") {
      setInlinedHtml("");
      return;
    }
    const baseHtml = buildHtmlDoc(selectedPage);
    const dir = assetBaseDir || status.output_dir || "";
    if (!dir) {
      setInlinedHtml(baseHtml);
      return;
    }
    let cancelled = false;
    setInlinedHtml(baseHtml);
    invoke<string>("inline_local_assets", { outputDir: dir, html: baseHtml })
      .then((res) => {
        if (!cancelled) setInlinedHtml(res);
      })
      .catch(() => {
        // fallback to baseHtml
      });
    return () => {
      cancelled = true;
    };
  }, [selectedPage, activeTab, assetBaseDir, status.output_dir]);

  // Actions
  const handleTestConnection = async () => {
    setTestingConn(true);
    persistIfNeeded();
    setConnFeedback({ ok: null, text: "연결 테스트 중..." });
    try {
      const res = await invoke<TestConnectionResponse>("test_connection", {
        url: serverUrl,
        apiKey,
        timeoutSecs: 20,
      });
      setStatus((prev) => ({ ...prev, api_key_masked: res.api_key_masked }));
      setConnFeedback({ ok: res.ok, text: `${res.message} (${res.endpoint})` });
      pushLocalLog(res.ok ? "success" : "error", `연결 테스트: ${res.message}`);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setConnFeedback({ ok: false, text: msg });
      pushLocalLog("error", `연결 테스트 오류: ${msg}`);
    } finally {
      setTestingConn(false);
    }
  };

  const handleStartScrape = async () => {
    persistIfNeeded();
    try {
      lastFetchedCountRef.current = 0;
      setPages([]);
      setSelectedId(null);
      await invoke<string>("start_scrape", {
        url: serverUrl,
        apiKey,
        delayMs: Math.max(0, Number(delayMs) || 200),
        timeoutSecs: 30,
      });
      await refreshStatus();
    } catch (e) {
      pushLocalLog("error", e instanceof Error ? e.message : String(e));
    }
  };

  const handleStopScrape = async () => {
    try {
      const msg = await invoke<string>("stop_scrape");
      pushLocalLog("warn", msg);
      await refreshStatus();
    } catch (e) {
      pushLocalLog("error", e instanceof Error ? e.message : String(e));
    }
  };

  const handleClearSaved = () => {
    localStorage.removeItem(STORAGE_KEY);
    setRememberConn(false);
    setServerUrl("");
    setApiKey("");
    setDelayMs(200);
    setConnFeedback({ ok: null, text: "저장된 연결 정보를 초기화했습니다." });
  };

  const handleOpenLocalFile = async () => {
    try {
      const picked = await open({
        title: "Wiki.js 내보내기 파일 불러오기 (.json / .js)",
        multiple: false,
        filters: [{ name: "Wiki Data", extensions: ["json", "js"] }],
      });
      if (!picked || typeof picked !== "string") return;
      const raw = await invoke<string>("read_text_file", { path: picked });
      const bundle = parseWikiDataText(raw);
      setPages(bundle.pages);
      const name = picked.split(/[\\/]/).pop() ?? picked;
      const parentDir = picked.replace(/[\\/][^\\/]+$/, "");
      setAssetBaseDir(bundle.meta?.output_dir || parentDir);
      setSourceLabel(name);
      setSelectedId(bundle.pages[0]?.id ?? null);
      pushLocalLog("success", `로컬 파일 로드 완료: ${name} (${bundle.pages.length}개 페이지)`);
    } catch (e) {
      pushLocalLog("error", `파일 로드 실패: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleDropFile = async (file: File) => {
    try {
      const text = await file.text();
      const bundle = parseWikiDataText(text);
      setPages(bundle.pages);
      setSourceLabel(file.name);
      setSelectedId(bundle.pages[0]?.id ?? null);
      pushLocalLog("success", `드롭 파일 로드 완료: ${file.name} (${bundle.pages.length}개 페이지)`);
    } catch (e) {
      pushLocalLog("error", `드롭 파일 파싱 실패: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleExportZip = async () => {
    if (!pages.length) {
      pushLocalLog("warn", "내보낼 페이지가 없습니다.");
      return;
    }
    const dest = await save({
      title: "전체 ZIP 아카이브 저장",
      defaultPath: "exported_wiki.zip",
      filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
    });
    if (!dest) return;
    try {
      await invoke("export_zip", { destPath: dest, pagesOverride: pages });
      pushLocalLog("success", `ZIP 저장 완료: ${dest}`);
    } catch (e) {
      pushLocalLog("error", `ZIP 저장 실패: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleExportJson = async () => {
    if (!pages.length) return;
    const dest = await save({
      title: "전체 JSON 데이터 저장",
      defaultPath: "wiki_data.json",
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!dest) return;
    const bundle: WikiExportBundle = {
      meta: {
        source_url: sourceLabel || status.source_url,
        exported_at: new Date().toISOString(),
        total_pages: pages.length,
        failed_count: status.failed_count,
        output_dir: status.output_dir ?? "",
      },
      pages,
    };
    try {
      await invoke("write_text_file", {
        destPath: dest,
        content: JSON.stringify(bundle, null, 2),
      });
      pushLocalLog("success", `JSON 저장 완료: ${dest}`);
    } catch (e) {
      pushLocalLog("error", `JSON 저장 실패: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleExportJs = async () => {
    if (!pages.length) return;
    const dest = await save({
      title: "전체 JS 데이터 저장 (window.WIKI_DATA)",
      defaultPath: "wiki_data.js",
      filters: [{ name: "JavaScript", extensions: ["js"] }],
    });
    if (!dest) return;
    const bundle: WikiExportBundle = {
      meta: {
        source_url: sourceLabel || status.source_url,
        exported_at: new Date().toISOString(),
        total_pages: pages.length,
        failed_count: status.failed_count,
        output_dir: status.output_dir ?? "",
      },
      pages,
    };
    try {
      await invoke("write_text_file", {
        destPath: dest,
        content: `window.WIKI_DATA = ${JSON.stringify(bundle, null, 2)};\n`,
      });
      pushLocalLog("success", `JS 저장 완료: ${dest}`);
    } catch (e) {
      pushLocalLog("error", `JS 저장 실패: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleExportSingle = async (format: "md" | "html") => {
    if (!selectedPage) return;
    const dest = await save({
      title: `개별 ${format.toUpperCase()} 저장`,
      defaultPath: safeFilename(selectedPage.path, format),
      filters: [
        {
          name: format === "md" ? "Markdown" : "HTML",
          extensions: [format],
        },
      ],
    });
    if (!dest) return;
    try {
      await invoke("export_page_file", { destPath: dest, page: selectedPage, format });
      pushLocalLog("success", `개별 파일 저장 완료: ${dest}`);
    } catch (e) {
      pushLocalLog("error", `저장 실패: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleOpenFolder = async () => {
    try {
      await invoke("open_output_folder");
    } catch (e) {
      pushLocalLog("warn", e instanceof Error ? e.message : String(e));
    }
  };

  const isRunning = status.phase === "running" || status.phase === "stopping";
  const pct =
    status.total > 0
      ? Math.min(100, Math.round(((status.completed + status.failed_count) / status.total) * 100))
      : 0;
  const phaseMeta = PHASE_LABEL[status.phase] ?? PHASE_LABEL.idle;

  return (
    <div
      className="flex h-screen flex-col bg-slate-950 text-slate-100"
      onDragOver={(e) => {
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setDragging(false);
      }}
      onDrop={(e) => {
        e.preventDefault();
        setDragging(false);
        const file = e.dataTransfer.files?.[0];
        if (file) void handleDropFile(file);
      }}
    >
      {dragging && (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center border-4 border-dashed border-blue-500 bg-slate-950/85 text-xl font-bold text-blue-200">
          여기에 .json 또는 .js 파일을 놓아 불러오기
        </div>
      )}

      {/* Top Toolbar */}
      <header className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-slate-900/95 px-4 py-2.5 backdrop-blur">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-blue-600 font-bold text-white shadow">
            W
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-sm font-bold tracking-tight text-white">
                Wiki.js Scraper &amp; Viewer
              </h1>
              <span className="rounded-full border border-blue-500/30 bg-blue-500/15 px-2 py-0.5 text-[10px] font-semibold text-blue-300">
                Tauri 2 · Rust · React 19
              </span>
            </div>
            <p className="text-[11px] text-slate-400">
              GraphQL 페이지 수집 · Markdown / HTML 오프라인 아카이브
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => setDeckOpen((v) => !v)}
            className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 text-xs font-semibold text-slate-200 transition hover:bg-slate-700"
          >
            {deckOpen ? <ChevronUp className="h-3.5 w-3.5" /> : <ChevronDown className="h-3.5 w-3.5" />}
            연결 / 제어
          </button>

          <button
            type="button"
            onClick={handleOpenLocalFile}
            className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 text-xs font-semibold text-slate-200 transition hover:bg-slate-700"
          >
            <Upload className="h-3.5 w-3.5" />
            파일 열기 (.json/.js)
          </button>

          <button
            type="button"
            onClick={handleOpenFolder}
            disabled={!status.output_dir}
            className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 text-xs font-semibold text-slate-200 transition hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            저장 폴더
          </button>

          <div className="mx-1 h-5 w-px bg-slate-800" />

          <button
            type="button"
            onClick={handleExportZip}
            disabled={!pages.length}
            className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 text-xs font-semibold text-slate-200 transition hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Archive className="h-3.5 w-3.5" />
            ZIP
          </button>
          <button
            type="button"
            onClick={handleExportJson}
            disabled={!pages.length}
            className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 text-xs font-semibold text-slate-200 transition hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <FileJson className="h-3.5 w-3.5" />
            JSON
          </button>
          <button
            type="button"
            onClick={handleExportJs}
            disabled={!pages.length}
            className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 text-xs font-semibold text-slate-200 transition hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <FileCode2 className="h-3.5 w-3.5" />
            JS
          </button>
        </div>
      </header>

      {/* Collapsible Connection & Control Deck */}
      {deckOpen && (
        <section className="grid shrink-0 grid-cols-1 gap-3 border-b border-slate-800 bg-slate-900/50 p-3 lg:grid-cols-2">
          {/* Connection Card */}
          <div className="flex flex-col gap-2.5 rounded-xl border border-slate-800 bg-slate-900 p-3.5">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-1.5 text-xs font-bold text-slate-200">
                <Globe className="h-3.5 w-3.5 text-blue-400" />
                연결 설정 (동적 GraphQL)
              </div>
              <span className="text-[11px] text-slate-400">
                Key: {status.api_key_masked}
              </span>
            </div>

            <div className="grid grid-cols-[1fr_110px] gap-2">
              <div className="flex flex-col gap-1">
                <label className="text-[11px] font-medium text-slate-400">
                  대상 Wiki.js 서버 URL
                </label>
                <input
                  type="url"
                  value={serverUrl}
                  onChange={(e) => setServerUrl(e.target.value)}
                  placeholder="http://10.10.70.75:8080 또는 https://wiki.example.com"
                  className="h-9 rounded-lg border border-slate-700 bg-slate-950 px-3 text-xs text-slate-100 placeholder-slate-500 outline-none focus:border-blue-500"
                />
              </div>
              <div className="flex flex-col gap-1">
                <label className="text-[11px] font-medium text-slate-400">
                  지연 (ms)
                </label>
                <input
                  type="number"
                  min={0}
                  max={10000}
                  step={50}
                  value={delayMs}
                  onChange={(e) => setDelayMs(Number(e.target.value))}
                  className="h-9 rounded-lg border border-slate-700 bg-slate-950 px-2.5 text-xs text-slate-100 outline-none focus:border-blue-500"
                />
              </div>
            </div>

            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between gap-2">
                <label className="text-[11px] font-medium text-slate-400">
                  API Key (비워두면 공개 접근)
                </label>
                {envInfo.found && (
                  <span
                    title={envInfo.path ?? ".env"}
                    className="rounded-full border border-emerald-500/35 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-semibold text-emerald-300"
                  >
                    .env 자동 로드 ({envInfo.masked})
                  </span>
                )}
              </div>
              <div className="flex gap-1.5">
                <input
                  type={showKey ? "text" : "password"}
                  value={apiKey}
                  onChange={(e) => setApiKey(e.target.value)}
                  placeholder="Bearer JWT / API Token"
                  autoComplete="off"
                  className="h-9 flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 text-xs text-slate-100 placeholder-slate-500 outline-none focus:border-blue-500"
                />
                <button
                  type="button"
                  onClick={() => setShowKey((v) => !v)}
                  className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-slate-700 bg-slate-800 text-slate-300 transition hover:bg-slate-700"
                  title={showKey ? "숨기기" : "보기"}
                >
                  {showKey ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
              <div className="flex items-center gap-3">
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-slate-400">
                  <input
                    type="checkbox"
                    checked={rememberConn}
                    onChange={(e) => {
                      const next = e.target.checked;
                      setRememberConn(next);
                      persistIfNeeded(next);
                    }}
                    className="h-3.5 w-3.5 rounded border-slate-600 bg-slate-950 accent-blue-500"
                  />
                  로컬 저장
                </label>
                <button
                  type="button"
                  onClick={handleClearSaved}
                  className="inline-flex items-center gap-1 text-[11px] text-slate-400 transition hover:text-slate-200"
                >
                  <RotateCcw className="h-3 w-3" />
                  초기화
                </button>
              </div>

              <button
                type="button"
                onClick={handleTestConnection}
                disabled={testingConn}
                className="inline-flex h-9 items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 text-xs font-semibold text-white transition hover:bg-blue-500 disabled:opacity-50"
              >
                {testingConn && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                연결 테스트
              </button>
            </div>

            <div
              className={`flex items-start gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] ${
                connFeedback.ok === true
                  ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                  : connFeedback.ok === false
                    ? "border-rose-500/40 bg-rose-500/10 text-rose-300"
                    : "border-slate-800 bg-slate-950/70 text-slate-400"
              }`}
            >
              {connFeedback.ok === true && (
                <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              )}
              {connFeedback.ok === false && (
                <XCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              )}
              <span className="break-all">{connFeedback.text}</span>
            </div>
          </div>

          {/* Control Card */}
          <div className="flex flex-col gap-2.5 rounded-xl border border-slate-800 bg-slate-900 p-3.5">
            <div className="flex items-center justify-between">
              <div className="text-xs font-bold text-slate-200">
                수집 제어 및 실시간 로그
              </div>
              <span
                className={`rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${phaseMeta.cls}`}
              >
                {phaseMeta.label}
              </span>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handleStartScrape}
                disabled={isRunning}
                className="inline-flex h-9 items-center gap-1.5 rounded-lg bg-emerald-600 px-3.5 text-xs font-semibold text-white transition hover:bg-emerald-500 disabled:cursor-not-allowed disabled:opacity-45"
              >
                <Play className="h-3.5 w-3.5" />
                전체 스크래핑 시작
              </button>
              <button
                type="button"
                onClick={handleStopScrape}
                disabled={status.phase !== "running"}
                className="inline-flex h-9 items-center gap-1.5 rounded-lg bg-rose-600 px-3.5 text-xs font-semibold text-white transition hover:bg-rose-500 disabled:cursor-not-allowed disabled:opacity-45"
              >
                <Square className="h-3.5 w-3.5" />
                중지
              </button>
              <span className="ml-auto text-xs font-medium text-slate-400">
                페이지 {status.completed}/{status.total} (실패 {status.failed_count}) · 이미지 {status.images_downloaded} (실패 {status.images_failed}) · {pct}%
              </span>
            </div>

            <div className="h-2.5 w-full overflow-hidden rounded-full border border-slate-800 bg-slate-950">
              <div
                className="h-full bg-gradient-to-r from-blue-500 to-cyan-400 transition-all duration-300"
                style={{ width: `${pct}%` }}
              />
            </div>

            <div className="h-4 truncate text-[11px] text-slate-400">
              {status.current_page ||
                (status.output_dir ? `저장 경로: ${status.output_dir}` : "")}
            </div>

            <div className="h-[104px] overflow-y-auto rounded-lg border border-slate-800 bg-slate-950 p-2 font-mono text-[11px] leading-relaxed">
              {combinedLogs.length === 0 ? (
                <div className="text-slate-500">
                  [준비] 스크래핑 로그 또는 로컬 파일 로드 상태가 여기에 표시됩니다.
                </div>
              ) : (
                combinedLogs.map((entry, idx) => (
                  <div
                    key={idx}
                    className={
                      entry.level === "error"
                        ? "text-rose-400"
                        : entry.level === "success"
                          ? "text-emerald-400"
                          : entry.level === "warn"
                            ? "text-amber-300"
                            : "text-slate-300"
                    }
                  >
                    [{entry.time}] {entry.message}
                  </div>
                ))
              )}
              <div ref={logEndRef} />
            </div>
          </div>
        </section>
      )}

      {/* Main Split Workspace */}
      <main className="grid min-h-0 flex-1 grid-cols-1 md:grid-cols-[310px_1fr]">
        {/* Sidebar */}
        <aside className="flex min-h-0 flex-col border-b border-slate-800 bg-slate-900/60 md:border-r md:border-b-0">
          <div className="flex flex-col gap-2 border-b border-slate-800 p-3">
            <div className="relative">
              <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-slate-500" />
              <input
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="제목 / 경로 / 본문 검색..."
                className="h-9 w-full rounded-lg border border-slate-700 bg-slate-950 pr-3 pl-8 text-xs text-slate-100 placeholder-slate-500 outline-none focus:border-blue-500"
              />
            </div>
            <div className="flex items-center justify-between text-[11px] text-slate-400">
              <span>
                표시 {filteredPages.length} / 총 {pages.length}개
              </span>
              <span className="max-w-[160px] truncate">{sourceLabel}</span>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto p-2">
            {groupedPages.length === 0 ? (
              <div className="px-3 py-10 text-center text-xs text-slate-500">
                표시할 페이지가 없습니다.
                <br />
                스크래핑을 시작하거나 <code>.json</code> / <code>.js</code> 파일을 불러오세요.
              </div>
            ) : (
              groupedPages.map(([grp, items]) => (
                <div key={grp} className="mb-2">
                  <div className="px-2 py-1 text-[10px] font-bold tracking-wider text-blue-400 uppercase">
                    {grp} ({items.length})
                  </div>
                  <div className="flex flex-col gap-0.5">
                    {items.map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => setSelectedId(p.id)}
                        className={`flex w-full flex-col rounded-lg border px-2.5 py-2 text-left transition ${
                          selectedId === p.id
                            ? "border-blue-500/50 bg-blue-500/15 text-white"
                            : "border-transparent text-slate-200 hover:bg-slate-800/80"
                        }`}
                      >
                        <span className="truncate text-xs font-semibold">{p.title}</span>
                        <span className="truncate text-[10px] text-slate-400">
                          /{p.path.replace(/^\/+/, "")}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
              ))
            )}
          </div>
        </aside>

        {/* Preview Pane */}
        <section className="flex min-h-0 min-w-0 flex-col bg-slate-950">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-slate-900/70 px-4 py-2">
            <div className="inline-flex overflow-hidden rounded-lg border border-slate-700 bg-slate-950">
              <button
                type="button"
                onClick={() => setActiveTab("html")}
                className={`inline-flex h-8 items-center gap-1.5 px-3 text-xs font-semibold transition ${
                  activeTab === "html"
                    ? "bg-blue-600 text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                <FileText className="h-3.5 w-3.5" />
                HTML 렌더링
              </button>
              <button
                type="button"
                onClick={() => setActiveTab("md")}
                className={`inline-flex h-8 items-center gap-1.5 px-3 text-xs font-semibold transition ${
                  activeTab === "md"
                    ? "bg-blue-600 text-white"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                <Code2 className="h-3.5 w-3.5" />
                Markdown 원문
              </button>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => handleExportSingle("md")}
                disabled={!selectedPage}
                className="inline-flex h-8 items-center gap-1 rounded-lg border border-slate-700 bg-slate-800 px-2.5 text-[11px] font-semibold text-slate-200 transition hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-40"
              >
                <Download className="h-3 w-3" />
                개별 .md
              </button>
              <button
                type="button"
                onClick={() => handleExportSingle("html")}
                disabled={!selectedPage}
                className="inline-flex h-8 items-center gap-1 rounded-lg border border-slate-700 bg-slate-800 px-2.5 text-[11px] font-semibold text-slate-200 transition hover:bg-slate-700 disabled:cursor-not-allowed disabled:opacity-40"
              >
                <Download className="h-3 w-3" />
                개별 .html
              </button>
            </div>
          </div>

          {selectedPage && (
            <div className="shrink-0 border-b border-slate-800 bg-slate-900/40 px-5 py-3">
              <h2 className="text-base font-bold text-white">{selectedPage.title}</h2>
              <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-slate-400">
                <span>
                  <strong className="text-slate-300">Path:</strong> {selectedPage.path}
                </span>
                {selectedPage.locale && (
                  <span>
                    <strong className="text-slate-300">Locale:</strong> {selectedPage.locale}
                  </span>
                )}
                {selectedPage.updatedAt && (
                  <span>
                    <strong className="text-slate-300">Updated:</strong> {selectedPage.updatedAt}
                  </span>
                )}
                {selectedPage.tags.map((t) => (
                  <span
                    key={t}
                    className="rounded-full bg-blue-500/15 px-2 py-0.5 text-[10px] font-semibold text-blue-300"
                  >
                    #{t}
                  </span>
                ))}
              </div>
            </div>
          )}

          <div className="min-h-0 flex-1 overflow-auto p-4">
            {!selectedPage ? (
              <div className="mx-auto mt-14 max-w-md rounded-2xl border-2 border-dashed border-slate-800 bg-slate-900/50 p-8 text-center">
                <h3 className="text-sm font-bold text-slate-200">
                  표시할 페이지를 선택하세요
                </h3>
                <p className="mt-2 text-xs leading-relaxed text-slate-400">
                  Wiki.js 서버에서 스크래핑을 시작하거나, 상단의{" "}
                  <strong className="text-slate-200">[파일 열기]</strong> 버튼 또는 Drag &amp; Drop으로{" "}
                  <code className="text-blue-300">.json</code> /{" "}
                  <code className="text-blue-300">.js</code> 파일을 불러올 수 있습니다.
                </p>
              </div>
            ) : activeTab === "html" ? (
              <iframe
                title={selectedPage.title}
                sandbox="allow-same-origin"
                srcDoc={inlinedHtml || buildHtmlDoc(selectedPage)}
                className="h-full min-h-[540px] w-full rounded-xl border border-slate-800 bg-white"
              />
            ) : (
              <pre className="whitespace-pre-wrap break-words rounded-xl border border-slate-800 bg-slate-900 p-4 font-mono text-xs leading-relaxed text-slate-200">
                {buildMarkdownDoc(selectedPage)}
              </pre>
            )}
          </div>
        </section>
      </main>
    </div>
  );
}
