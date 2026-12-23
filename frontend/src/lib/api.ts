import type {
  RepositoryAnalysis,
  RecreationPrompt,
  SessionHistoryItem,
  ChatMessage,
} from '../types';

/**
 * Detect whether the app is running inside the native Tauri v2 + Rust desktop shell.
 */
export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * Safe wrapper around Tauri v2's IPC invoke bridge.
 * Uses window.__TAURI_INTERNALS__.invoke directly to avoid hard bundler coupling
 * when running the Untitled UI React frontend standalone in a browser.
 */
export async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error(`Tauri runtime unavailable for command: ${cmd}`);
  }
  const internals = (window as any).__TAURI_INTERNALS__;
  return await internals.invoke(cmd, args ?? {});
}

/**
 * Resolves the active HTTP backend URL when running outside Tauri (e.g. Vite dev or legacy sidecar).
 */
export function getApiBase(): string {
  const envUrl = (import.meta as any).env?.PUBLIC_API_URL;
  if (envUrl) return String(envUrl).replace(/\/$/, '');

  if (typeof window !== 'undefined') {
    const desktopApi = (window as any).grisDesktop?.apiBase;
    if (desktopApi) return String(desktopApi).replace(/\/$/, '');

    const { protocol, hostname, port, origin } = window.location;
    if (protocol.startsWith('http') && port !== '3000' && port !== '5173') {
      return origin;
    }
    if (hostname) {
      return `http://${hostname}:8000`;
    }
  }
  return 'http://127.0.0.1:8000';
}

export function getWsBase(): string {
  return getApiBase().replace(/^http/, 'ws');
}

export interface DesktopConfig {
  provider_preset: string;
  base_url: string;
  model_id: string;
  theme: string;
  first_run_complete: boolean;
  has_api_key?: boolean;
  has_github_token?: boolean;
}

export interface SaveConfigInput {
  provider_preset?: string;
  base_url?: string;
  model_id?: string;
  api_key?: string;
  github_token?: string;
  theme?: string;
  first_run_complete?: boolean;
}

export interface RustHealthStats {
  status: string;
  session_count: number;
  complete_count: number;
  db_path: string;
  db_size_kb: number;
  disk_free_gb: number;
}

interface RustSessionRecord {
  id: number;
  repo_url: string;
  repo_name: string;
  language: string;
  file_count: number;
  generated_prompt: string;
  model_used: string;
  source_license: string;
  created_at: string;
  status: string;
  secret_warnings: number;
}

export interface RedactionItem {
  file: string;
  line: number;
  rule: string;
  preview: string;
}

export interface DependencyItem {
  name: string;
  version: string;
  source: string;
}

export interface DiagnosticsInfo {
  app_version: string;
  os: string;
  arch: string;
  provider: string;
  model: string;
  db_path: string;
  total_sessions: number;
  log_path: string;
  recent_logs: string;
}

export interface SymbolNode {
  id: number;
  session_id: number;
  file_path: string;
  name: string;
  kind: string;
  line: number;
  signature: string;
}

export interface FileSliceLine {
  line_number: number;
  text: string;
}

export interface FileSlice {
  file_path: string;
  start_line: number;
  end_line: number;
  total_lines: number;
  highlight_line: number;
  lines: FileSliceLine[];
}

export interface GraphSummary {
  session_id: number;
  file_count: number;
  symbol_count: number;
  edge_count: number;
  top_symbols: SymbolNode[];
}

export interface ChatRouteMeta {
  tier: 0 | 1 | 2;
  tier_label: string;
  estimated_tokens: number;
  matched_symbols: number;
}

export interface ChatThreadRecord {
  id: number;
  session_id?: number | null;
  repo_name: string;
  title: string;
  message_count: number;
  created_at: string;
  updated_at: string;
  source?: 'desktop' | 'cli' | string;
  thread_key?: string;
}

export interface StoredChatMessage {
  id: number;
  thread_id: number;
  role: 'user' | 'assistant' | string;
  content: string;
  route_meta_json?: string | null;
  created_at: string;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  release_notes: string;
  asset_name?: string | null;
  asset_download_url?: string | null;
  published_at?: string | null;
}

export interface ChangedFileEntry {
  path: string;
  status: string;
}

export interface ImpactedModule {
  file: string;
  reason: string;
}

export interface BlastRadiusReport {
  session_id: number;
  repo_name: string;
  diff_source: 'working_tree' | 'last_commit' | 'graph_snapshot' | string;
  changed_files: ChangedFileEntry[];
  impacted_modules: ImpactedModule[];
  license_spdx: string;
  license_risk: 'Permissive' | 'Copyleft' | 'Unknown' | string;
  license_note: string;
  secret_warnings_in_diff: number;
}

interface RustAnalysisPayload {
  session_id: number;
  repo_name: string;
  branch: string;
  file_count: number;
  primary_language: string;
  languages: Array<{ name: string; files?: number; percentage: number }>;
  source_license: string;
  secret_warnings: number;
  redactions?: RedactionItem[];
  dependencies?: DependencyItem[];
  estimated_tokens?: number;
  mode_used?: string;
  prompt: string;
}

export interface ProviderModelInfo {
  id: string;
  name: string;
  is_free: boolean;
  context_length?: number;
  pricing_prompt?: string;
  pricing_completion?: string;
}

export interface DetectedProvider {
  provider: string;
  baseUrl: string;
  label: string;
}

/**
 * Auto-detect LLM provider & endpoint from API key prefix.
 */
export function detectProviderFromKey(rawKey: string): DetectedProvider | null {
  const key = rawKey.trim();
  if (!key) return null;
  if (key.startsWith('sk-or-v1-') || key.startsWith('sk-or-')) {
    return { provider: 'OpenRouter', baseUrl: 'https://openrouter.ai/api/v1', label: 'OpenRouter' };
  }
  if (key.startsWith('gsk_')) {
    return { provider: 'Groq', baseUrl: 'https://api.groq.com/openai/v1', label: 'Groq' };
  }
  if (key.startsWith('AIza')) {
    return {
      provider: 'Gemini',
      baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
      label: 'Google Gemini',
    };
  }
  if (key.startsWith('xai-')) {
    return { provider: 'xAI', baseUrl: 'https://api.x.ai/v1', label: 'xAI' };
  }
  if (key.startsWith('hf_')) {
    return { provider: 'HuggingFace', baseUrl: 'https://router.huggingface.co/v1', label: 'HuggingFace' };
  }
  if (key.startsWith('fw_')) {
    return { provider: 'Fireworks', baseUrl: 'https://api.fireworks.ai/inference/v1', label: 'Fireworks AI' };
  }
  if (key.startsWith('tgp_v1_')) {
    return { provider: 'Together', baseUrl: 'https://api.together.xyz/v1', label: 'Together AI' };
  }
  if (key.startsWith('sk-ant-')) {
    return { provider: 'Anthropic', baseUrl: 'https://api.anthropic.com/v1', label: 'Anthropic' };
  }
  if (key.startsWith('sk-proj-') || key.startsWith('sk-')) {
    return { provider: 'OpenAI', baseUrl: 'https://api.openai.com/v1', label: 'OpenAI' };
  }
  return null;
}

export class ApiService {
  /**
   * Validate GitHub repository URL or local folder path
   */
  static validateRepoUrl(url: string): {
    valid: boolean;
    isLocal?: boolean;
    owner?: string;
    repo?: string;
    error?: string;
  } {
    const cleaned = url.trim().replace(/^["']|["']$/g, '');
    if (!cleaned) {
      return { valid: false, error: 'Enter a GitHub URL or select a local repository folder.' };
    }

    // Windows path (C:\..., D:/..., \\server\share) or Unix absolute/home path (/..., ~/...)
    const isWindowsPath = /^[a-zA-Z]:[\\/]/.test(cleaned) || /^\\\\[^\\]+\\[^\\]+/.test(cleaned);
    const isUnixPath = cleaned.startsWith('/') || cleaned.startsWith('~/');
    if (isWindowsPath || isUnixPath) {
      const segments = cleaned.replace(/[\\/]+$/, '').split(/[\\/]/).filter(Boolean);
      const folderName = segments[segments.length - 1] || 'workspace';
      return {
        valid: true,
        isLocal: true,
        owner: 'local',
        repo: folderName,
      };
    }

    const regex = /^https?:\/\/(www\.)?github\.com\/([a-zA-Z0-9_-]+)\/([a-zA-Z0-9._-]+?)(\.git)?\/?$/;
    const match = cleaned.match(regex);
    if (!match) {
      return {
        valid: false,
        error: 'Enter a valid GitHub URL (https://github.com/owner/repo) or a local folder path.',
      };
    }
    return {
      valid: true,
      isLocal: false,
      owner: match[2],
      repo: match[3].replace(/\.git$/, ''),
    };
  }

  /**
   * Open native OS folder picker dialog via Rust/Tauri
   */
  static async pickLocalFolder(): Promise<string | null> {
    if (!isTauriRuntime()) {
      return null;
    }
    return await tauriInvoke<string | null>('cmd_pick_local_folder');
  }

  /**
   * Get application config from Rust backend (Tauri) or HTTP fallback
   */
  static async getConfig(): Promise<DesktopConfig> {
    if (isTauriRuntime()) {
      return await tauriInvoke<DesktopConfig>('cmd_get_config');
    }
    const res = await fetch(`${getApiBase()}/api/config`);
    if (!res.ok) throw new Error(`Config fetch failed (${res.status})`);
    return await res.json();
  }

  /**
   * Save application config to Rust backend (Tauri) or HTTP fallback
   */
  static async saveConfig(input: SaveConfigInput): Promise<boolean> {
    if (isTauriRuntime()) {
      return await tauriInvoke<boolean>('cmd_save_config', { input });
    }
    const res = await fetch(`${getApiBase()}/api/config`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(input),
    });
    if (!res.ok) throw new Error(`Config save failed (${res.status})`);
    return true;
  }

  /**
   * List available models (with free/paid metadata) for the given or configured provider
   */
  static async listModels(params?: {
    base_url?: string;
    api_key?: string;
  }): Promise<ProviderModelInfo[]> {
    if (isTauriRuntime()) {
      const raw = await tauriInvoke<Array<ProviderModelInfo | string>>('cmd_list_models', {
        baseUrl: params?.base_url || undefined,
        apiKey: params?.api_key || undefined,
      });
      return (Array.isArray(raw) ? raw : []).map((item) =>
        typeof item === 'string'
          ? { id: item, name: item, is_free: item.toLowerCase().includes(':free') }
          : item,
      );
    }
    const res = await fetch(`${getApiBase()}/api/models`);
    if (!res.ok) return [];
    const data = await res.json();
    const arr = Array.isArray(data) ? data : data.models || [];
    return arr.map((item: any) =>
      typeof item === 'string'
        ? { id: item, name: item, is_free: item.toLowerCase().includes(':free') }
        : item,
    );
  }

  /**
   * Verify LLM provider connectivity
   */
  static async testConnection(params?: {
    api_key?: string;
    base_url?: string;
    model_id?: string;
  }): Promise<{ ok: boolean; message: string }> {
    if (isTauriRuntime()) {
      return await tauriInvoke<{ ok: boolean; message: string }>('cmd_test_connection', {
        apiKey: params?.api_key ?? null,
        baseUrl: params?.base_url ?? null,
        modelId: params?.model_id ?? null,
      });
    }
    const res = await fetch(`${getApiBase()}/api/test-connection`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(params ?? {}),
    });
    if (!res.ok) return { ok: false, message: `HTTP ${res.status}` };
    return await res.json();
  }

  /**
   * Check backend & SQLite database health
   */
  static async getHealth(): Promise<RustHealthStats> {
    if (isTauriRuntime()) {
      return await tauriInvoke<RustHealthStats>('cmd_health');
    }
    const res = await fetch(`${getApiBase()}/api/health`);
    if (!res.ok) throw new Error(`Health check failed (${res.status})`);
    return await res.json();
  }

  /**
   * Start a new repository reverse intelligence analysis job
   */
  static async startAnalysis(
    repoUrl: string,
    mode: 'offline' | 'blueprint' = 'blueprint',
    tokenBudget: number = 32000,
  ): Promise<RepositoryAnalysis> {
    if (isTauriRuntime()) {
      const payload = await tauriInvoke<RustAnalysisPayload>('cmd_analyze_repo', {
        url: repoUrl,
        mode,
        tokenBudget,
      });
      const isLocal = payload.repo_name.startsWith('local/');
      return {
        id: String(payload.session_id),
        sessionId: payload.session_id,
        repoName: payload.repo_name,
        name: payload.repo_name.includes('/') ? payload.repo_name.split('/').pop() || payload.repo_name : payload.repo_name,
        owner: isLocal ? 'local' : (repoUrl.split('/').slice(-2, -1)[0] ?? ''),
        url: repoUrl,
        branch: payload.branch || (isLocal ? 'local' : 'main'),
        description: `Scanned ${payload.file_count} files (${payload.primary_language}, ${payload.source_license}). ${payload.secret_warnings} secrets redacted (~${payload.estimated_tokens ?? 0} tokens).`,
        stars: 0,
        forks: 0,
        primaryLanguage: payload.primary_language,
        fileCount: payload.file_count,
        totalFiles: payload.file_count,
        analyzedAt: new Date().toISOString(),
        languages: payload.languages.map((l) => ({
          name: l.name,
          percentage: l.percentage,
          color: '#7f56d9',
        })),
        techStack: [payload.primary_language],
        recreationPrompt: payload.prompt,
        redactions: payload.redactions ?? [],
        dependencies: payload.dependencies ?? [],
        estimatedTokens: payload.estimated_tokens ?? 0,
        modeUsed: payload.mode_used ?? mode,
        secretWarnings: payload.secret_warnings ?? 0,
        license: payload.source_license,
      } as unknown as RepositoryAnalysis;
    }

    const API_BASE = getApiBase();
    const response = await fetch(`${API_BASE}/api/analysis/start`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ url: repoUrl, mode, tokenBudget }),
    });
    if (!response.ok) {
      throw new Error(`Analysis start failed (${response.status})`);
    }
    return await response.json();
  }

  /**
   * Fetch generated Recreation System Prompt for a repo
   */
  static async getRecreationPrompt(repoId: string): Promise<RecreationPrompt> {
    if (isTauriRuntime()) {
      const sess = await tauriInvoke<RustSessionRecord | null>('cmd_get_session', {
        id: Number(repoId),
      });
      if (!sess) throw new Error(`Could not load session ${repoId}`);
      return {
        id: String(sess.id),
        repoName: sess.repo_name,
        content: sess.generated_prompt,
        createdAt: sess.created_at,
        model: sess.model_used,
      } as unknown as RecreationPrompt;
    }

    const API_BASE = getApiBase();
    const res = await fetch(`${API_BASE}/api/sessions/${repoId}`);
    if (res.ok) return await res.json();
    throw new Error(`Could not load session ${repoId}`);
  }

  /**
   * Fetch session history list
   */
  static async getHistory(query?: string): Promise<SessionHistoryItem[]> {
    if (isTauriRuntime()) {
      const rows = await tauriInvoke<RustSessionRecord[]>('cmd_list_sessions', {
        query: query ?? null,
      });
      return rows.map((r) => ({
        id: String(r.id),
        repoName: r.repo_name,
        repoUrl: r.repo_url,
        language: r.language,
        fileCount: r.file_count,
        createdAt: r.created_at,
        model: r.model_used,
        license: r.source_license,
        secretWarnings: r.secret_warnings,
      })) as unknown as SessionHistoryItem[];
    }

    const API_BASE = getApiBase();
    const res = await fetch(`${API_BASE}/api/sessions`);
    if (res.ok) return await res.json();
    return [];
  }

  /**
   * Delete a saved session
   */
  static async deleteSession(sessionId: string): Promise<void> {
    if (isTauriRuntime()) {
      await tauriInvoke<void>('cmd_delete_session', { id: Number(sessionId) });
      return;
    }
    const res = await fetch(`${getApiBase()}/api/sessions/${sessionId}`, { method: 'DELETE' });
    if (!res.ok) throw new Error(`Delete failed (${res.status})`);
  }

  /**
   * Export session to PDF, Markdown, AGENTS.md, .cursorrules, or CLAUDE.md (native offline Rust export inside Tauri)
   */
  static async exportPrompt(
    promptId: string,
    format: 'pdf' | 'markdown' | 'agents_md' | 'cursorrules' | 'claude_md',
  ): Promise<{ success: boolean; downloadUrl?: string; path?: string; filename: string }> {
    if (isTauriRuntime()) {
      const result = await tauriInvoke<{
        success: boolean;
        filename: string;
        path: string;
        format: string;
      }>('cmd_export_prompt', {
        id: Number(promptId),
        format,
      });
      return {
        success: result.success,
        filename: result.filename,
        path: result.path,
      };
    }
    const API_BASE = getApiBase();
    const res = await fetch(`${API_BASE}/api/export`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ promptId, format }),
    });
    if (res.ok) return await res.json();
    throw new Error(`Export failed (${res.status})`);
  }

  /**
   * Fetch local runtime diagnostics and recent rotating log tail
   */
  static async getDiagnostics(): Promise<DiagnosticsInfo | null> {
    if (!isTauriRuntime()) return null;
    return await tauriInvoke<DiagnosticsInfo>('cmd_get_diagnostics');
  }

  /**
   * Search indexed symbols in the local SQLite Code Graph
   */
  static async searchSymbols(sessionId: number, query: string, limit = 20): Promise<SymbolNode[]> {
    if (!isTauriRuntime()) return [];
    return await tauriInvoke<SymbolNode[]>('cmd_search_symbols', { sessionId, query, limit });
  }

  /**
   * Fetch an exact line-numbered code slice from the local SQLite Code Graph
   */
  static async getFileSlice(
    sessionId: number,
    filePath: string,
    line: number,
    radius = 18,
  ): Promise<FileSlice> {
    return await tauriInvoke<FileSlice>('cmd_get_file_slice', {
      sessionId,
      filePath,
      line,
      radius,
    });
  }

  /**
   * Fetch Code Graph summary stats for an indexed session
   */
  static async getGraphSummary(sessionId: number): Promise<GraphSummary | null> {
    if (!isTauriRuntime()) return null;
    return await tauriInvoke<GraphSummary>('cmd_get_graph_summary', { sessionId });
  }

  /**
   * Fetch incoming/outgoing import edges for a file or module
   */
  static async getSymbolNeighbors(
    sessionId: number,
    target: string,
  ): Promise<{ outgoing: Array<{ from_file: string; to_module: string }>; incoming: Array<{ from_file: string; to_module: string }> }> {
    if (!isTauriRuntime()) return { outgoing: [], incoming: [] };
    return await tauriInvoke('cmd_get_symbol_neighbors', { sessionId, target });
  }

  /**
   * Compute offline git diff blast-radius & SPDX license risk report for a session
   */
  static async computeBlastRadius(sessionId: number): Promise<BlastRadiusReport | null> {
    if (!isTauriRuntime()) return null;
    return await tauriInvoke<BlastRadiusReport>('cmd_compute_blast_radius', { sessionId });
  }

  /**
   * Stream chat message to Codebase Copilot (emits codeatlas:chat-chunk window events)
   */
  static async streamChatMessage(
    message: string,
    history: ChatMessage[],
    sessionId?: string,
  ): Promise<string> {
    if (isTauriRuntime()) {
      return await tauriInvoke<string>('cmd_chat_stream', {
        message,
        history: history.map((m) => ({ role: m.role, content: m.content })),
        sessionId: sessionId ? Number(sessionId) : null,
      });
    }
    const reply = await ApiService.sendChatMessage(message, history, sessionId);
    return reply.content || '';
  }

  /**
   * Cancel active streaming Copilot response
   */
  static async stopChatStream(): Promise<void> {
    if (isTauriRuntime()) {
      await tauriInvoke<void>('cmd_stop_chat');
    }
  }

  /**
   * List persisted Copilot chat threads sorted by latest activity
   */
  static async listChatThreads(): Promise<ChatThreadRecord[]> {
    if (isTauriRuntime()) {
      return await tauriInvoke<ChatThreadRecord[]>('cmd_list_chat_threads');
    }
    return [];
  }

  /**
   * Load messages for a persisted Copilot chat thread
   */
  static async getChatMessages(threadId: number): Promise<StoredChatMessage[]> {
    if (isTauriRuntime()) {
      return await tauriInvoke<StoredChatMessage[]>('cmd_get_chat_messages', { threadId });
    }
    return [];
  }

  /**
   * Create a new persisted Copilot chat thread
   */
  static async createChatThread(
    sessionId: number | null | undefined,
    repoName: string,
    title: string,
  ): Promise<ChatThreadRecord> {
    if (isTauriRuntime()) {
      return await tauriInvoke<ChatThreadRecord>('cmd_create_chat_thread', {
        sessionId: sessionId ?? null,
        repoName,
        title,
      });
    }
    const now = new Date().toISOString();
    return {
      id: Date.now(),
      session_id: sessionId ?? null,
      repo_name: repoName,
      title,
      message_count: 0,
      created_at: now,
      updated_at: now,
    };
  }

  /**
   * Append a message turn to a persisted Copilot chat thread
   */
  static async appendChatMessage(
    threadId: number,
    role: 'user' | 'assistant',
    content: string,
    routeMeta?: ChatRouteMeta,
  ): Promise<number> {
    if (isTauriRuntime()) {
      return await tauriInvoke<number>('cmd_append_chat_message', {
        threadId,
        role,
        content,
        routeMetaJson: routeMeta ? JSON.stringify(routeMeta) : null,
      });
    }
    return Date.now();
  }

  /**
   * Delete a persisted Copilot chat thread and its messages
   */
  static async deleteChatThread(threadId: number): Promise<void> {
    if (isTauriRuntime()) {
      await tauriInvoke<void>('cmd_delete_chat_thread', { threadId });
    }
  }

  /**
   * Check GitHub Releases for a newer version of CodeAtlas
   */
  static async checkForUpdate(): Promise<UpdateInfo> {
    if (isTauriRuntime()) {
      return await tauriInvoke<UpdateInfo>('cmd_check_for_update');
    }
    return {
      current_version: '2.1.0',
      latest_version: '2.1.0',
      update_available: false,
      release_url: '',
      release_notes: '',
    };
  }

  /**
   * Download and launch the platform installer while preserving local SQLite data and API keys
   */
  static async installUpdate(downloadUrl: string, assetName: string): Promise<string> {
    if (isTauriRuntime()) {
      return await tauriInvoke<string>('cmd_install_update', { downloadUrl, assetName });
    }
    throw new Error('In-app updates are only available in the CodeAtlas desktop app.');
  }

  /**
   * Send chat message to Codebase Copilot
   */
  static async sendChatMessage(
    message: string,
    history: ChatMessage[],
    sessionId?: string,
  ): Promise<ChatMessage> {
    if (isTauriRuntime()) {
      const content = await tauriInvoke<string>('cmd_chat', {
        message,
        history: history.map((m) => ({ role: m.role, content: m.content })),
        sessionId: sessionId ? Number(sessionId) : null,
      });
      return {
        id: String(Date.now()),
        role: 'assistant',
        content,
        timestamp: new Date().toISOString(),
      } as unknown as ChatMessage;
    }

    const API_BASE = getApiBase();
    const res = await fetch(`${API_BASE}/api/chat`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ message, history }),
    });
    if (res.ok) return await res.json();
    throw new Error(`Chat failed (${res.status})`);
  }
}
