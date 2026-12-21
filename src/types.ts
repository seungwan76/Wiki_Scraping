export interface EnvConfigResponse {
  found: boolean;
  api_key: string;
  api_key_masked: string;
  source_path: string | null;
}

export interface TestConnectionResponse {
  ok: boolean;
  endpoint: string;
  api_key_masked: string;
  total_pages: number;
  status_code: number | null;
  message: string;
}

export interface ExportedPageRecord {
  id: number;
  path: string;
  locale: string;
  title: string;
  description: string;
  content: string;
  render: string;
  contentType: string;
  createdAt: string;
  updatedAt: string;
  tags: string[];
  md_file: string;
  html_file: string;
}

export interface FailedPage {
  id: number;
  path: string;
  title: string;
  error: string;
}

export interface LogEntry {
  time: string;
  level: "info" | "success" | "warn" | "error" | string;
  message: string;
}

export type ScrapePhase = "idle" | "running" | "stopping" | "completed" | "stopped" | "failed";

export interface ScrapeStatusResponse {
  phase: ScrapePhase;
  source_url: string;
  api_key_masked: string;
  output_dir: string | null;
  total: number;
  completed: number;
  failed_count: number;
  images_downloaded: number;
  images_failed: number;
  current_page: string | null;
  failed: FailedPage[];
  logs: LogEntry[];
  started_at: string | null;
  finished_at: string | null;
  error: string | null;
}

export interface ExportMeta {
  source_url: string;
  exported_at: string;
  total_pages: number;
  failed_count: number;
  output_dir: string;
}

export interface WikiExportBundle {
  meta?: Partial<ExportMeta>;
  pages: ExportedPageRecord[];
}
