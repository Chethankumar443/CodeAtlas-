'use client';
import React, { useEffect, useState, useCallback, useMemo } from 'react';
import {
  CheckIcon,
  AlertIcon,
  SyncIcon,
  SearchIcon,
  CpuIcon,
  SunIcon,
  MoonIcon,
  TrashIcon,
  CopyIcon,
  InfoIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Label } from '@/components/ui/label';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { SegmentedControl, SegmentedControlItem } from '@/components/ui/segmented-control';
import { Separator } from '@/components/ui/separator';
import {
  Dialog,
  DialogPopup,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from '@/components/ui/dialog';
import { AgentThinking } from '@/components/ui/agent-thinking';
import {
  ApiService,
  detectProviderFromKey,
  type ProviderModelInfo,
  type DiagnosticsInfo,
} from '../../lib/api';

interface SettingsPageProps {
  theme: 'light' | 'dark';
  onToggleTheme: () => void;
  onReplayTour?: () => void;
}

const PROVIDERS = [
  { id: 'OpenRouter', label: 'OpenRouter', url: 'https://openrouter.ai/api/v1' },
  { id: 'OpenAI', label: 'OpenAI', url: 'https://api.openai.com/v1' },
  { id: 'Groq', label: 'Groq', url: 'https://api.groq.com/openai/v1' },
  { id: 'Gemini', label: 'Gemini', url: 'https://generativelanguage.googleapis.com/v1beta/openai' },
  { id: 'DeepSeek', label: 'DeepSeek', url: 'https://api.deepseek.com/v1' },
  { id: 'xAI', label: 'xAI', url: 'https://api.x.ai/v1' },
  { id: 'Ollama', label: 'Ollama', url: 'http://localhost:11434/v1' },
  { id: 'Custom', label: 'Custom', url: '' },
];

function formatContext(ctx?: number): string {
  if (!ctx || ctx <= 0) return '';
  if (ctx >= 1_000_000) return `${(ctx / 1_000_000).toFixed(ctx % 1_000_000 === 0 ? 0 : 1)}M`;
  if (ctx >= 1_000) return `${Math.round(ctx / 1_000)}k`;
  return String(ctx);
}

export const SettingsPage: React.FC<SettingsPageProps> = ({ theme, onToggleTheme, onReplayTour }) => {
  const [hasApiKey, setHasApiKey] = useState(false);
  const [diagnostics, setDiagnostics] = useState<DiagnosticsInfo | null>(null);
  const [copiedDiag, setCopiedDiag] = useState(false);
  const [copiedMcp, setCopiedMcp] = useState(false);
  const [hasGithubToken, setHasGithubToken] = useState(false);
  const [apiKey, setApiKey] = useState('');
  const [detectedLabel, setDetectedLabel] = useState<string | null>(null);
  const [githubToken, setGithubToken] = useState('');
  const [modelId, setModelId] = useState('');
  const [baseUrl, setBaseUrl] = useState('https://openrouter.ai/api/v1');
  const [provider, setProvider] = useState('OpenRouter');

  const [models, setModels] = useState<ProviderModelInfo[]>([]);
  const [loadingModels, setLoadingModels] = useState(false);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [modelQuery, setModelQuery] = useState('');
  const [freeOnly, setFreeOnly] = useState(false);

  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);

  const [deleteOpen, setDeleteOpen] = useState(false);
  const [confirmText, setConfirmText] = useState('');
  const [deletedNotice, setDeletedNotice] = useState(false);

  const fetchProviderModels = useCallback(
    async (targetUrl: string, targetKey?: string, autoSelectFree = false) => {
      if (!targetUrl.trim()) return;
      setLoadingModels(true);
      setModelsError(null);
      try {
        const list = await ApiService.listModels({
          base_url: targetUrl,
          api_key: targetKey || undefined,
        });
        setModels(list);
        if (list.length > 0) {
          setModelId((current) => {
            const exists = list.some((m) => m.id === current);
            if (current && exists) return current;
            if (autoSelectFree) {
              const firstFree = list.find((m) => m.is_free);
              if (firstFree) return firstFree.id;
            }
            return list[0].id;
          });
        }
      } catch (err: any) {
        setModels([]);
        setModelsError(err?.message || 'Could not fetch models from provider.');
      } finally {
        setLoadingModels(false);
      }
    },
    [],
  );

  useEffect(() => {
    ApiService.getConfig()
      .then((c: any) => {
        const p = c.provider_preset || 'OpenAI';
        const url = c.base_url || 'https://api.openai.com/v1';
        setProvider(p);
        setBaseUrl(url);
        setModelId(c.model_id || '');
        setHasApiKey(Boolean(c.has_api_key));
        setHasGithubToken(Boolean(c.has_github_token));
        fetchProviderModels(url);
      })
      .catch(() => {});
  }, [fetchProviderModels]);

  const handleApiKeyChange = (nextKey: string) => {
    setApiKey(nextKey);
    setTestResult(null);

    const detected = detectProviderFromKey(nextKey);
    if (detected) {
      setDetectedLabel(detected.label);
      setProvider(detected.provider);
      setBaseUrl(detected.baseUrl);
    } else {
      setDetectedLabel(null);
    }
  };

  useEffect(() => {
    const trimmed = apiKey.trim();
    if (trimmed.length < 16) return;
    const timer = setTimeout(() => {
      const detected = detectProviderFromKey(trimmed);
      const targetUrl = detected?.baseUrl || baseUrl;
      if (targetUrl) {
        fetchProviderModels(targetUrl, trimmed, true);
      }
    }, 450);
    return () => clearTimeout(timer);
  }, [apiKey, baseUrl, fetchProviderModels]);

  const handleSelectProvider = (providerId: string) => {
    setProvider(providerId);
    setDetectedLabel(null);
    const preset = PROVIDERS.find((p) => p.id === providerId);
    if (preset && preset.url) {
      setBaseUrl(preset.url);
      fetchProviderModels(preset.url, apiKey.trim() || undefined, true);
    }
  };

  const freeCount = useMemo(() => models.filter((m) => m.is_free).length, [models]);

  const filteredModels = useMemo(() => {
    const q = modelQuery.trim().toLowerCase();
    return models.filter((m) => {
      if (freeOnly && !m.is_free) return false;
      if (!q) return true;
      return m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q);
    });
  }, [models, modelQuery, freeOnly]);

  const handleTest = async () => {
    if (!modelId.trim()) {
      setTestResult({ ok: false, message: 'Select a model from the list first.' });
      return;
    }
    setTesting(true);
    setTestResult(null);
    try {
      const res = await ApiService.testConnection({
        api_key: apiKey.trim() || undefined,
        base_url: baseUrl,
        model_id: modelId.trim(),
      });
      setTestResult(res);
    } catch (err: any) {
      setTestResult({ ok: false, message: err?.message || 'Connection failed.' });
    } finally {
      setTesting(false);
    }
  };

  const handleSave = async () => {
    if (!modelId.trim()) {
      setTestResult({ ok: false, message: 'Please select a model before saving.' });
      return;
    }
    setSaving(true);
    try {
      await ApiService.saveConfig({
        provider_preset: provider,
        base_url: baseUrl,
        model_id: modelId.trim(),
        theme,
        ...(apiKey.trim() ? { api_key: apiKey.trim() } : {}),
        ...(githubToken.trim() ? { github_token: githubToken.trim() } : {}),
      });
      if (apiKey.trim()) setHasApiKey(true);
      if (githubToken.trim()) setHasGithubToken(true);
      setApiKey('');
      setGithubToken('');
      setSaved(true);
      setTimeout(() => setSaved(false), 2000);
    } catch (err: any) {
      const msg = typeof err === 'string' ? err : err?.message || 'Could not save settings.';
      setTestResult({ ok: false, message: msg });
    } finally {
      setSaving(false);
    }
  };

  const handleConfirmDelete = async () => {
    if (confirmText.trim() !== 'DELETE') return;
    setDeleteOpen(false);
    setConfirmText('');
    try {
      const rows: any[] = await ApiService.getHistory();
      if (Array.isArray(rows)) {
        await Promise.allSettled(rows.map((r) => ApiService.deleteSession(String(r.id))));
      }
    } catch {}
    setDeletedNotice(true);
    setTimeout(() => setDeletedNotice(false), 3500);
  };

  return (
    <div className="flex-1 overflow-y-auto bg-background px-8 py-8 gris-rise">
      <div className="mx-auto flex max-w-[680px] flex-col gap-7">
        {/* Header */}
        <div className="flex items-center justify-between gap-4">
          <div>
            <h1 className="text-[18px] font-semibold tracking-tight text-foreground">
              Settings
            </h1>
            <p className="mt-0.5 text-[12.5px] text-muted-foreground">
              Paste an API key to auto-detect the provider, filter free models, and manage local storage.
            </p>
          </div>

          <Button variant="outline" size="xs" onClick={onToggleTheme}>
            {theme === 'light' ? <MoonIcon size={12} /> : <SunIcon size={12} />}
            <span>{theme === 'light' ? 'Dark' : 'Light'}</span>
          </Button>
        </div>

        {deletedNotice && (
          <Alert variant="error">
            <AlertIcon size={14} />
            <AlertDescription>All local SQLite sessions have been cleared.</AlertDescription>
          </Alert>
        )}

        <Separator />

        {/* 1. API Key & Provider */}
        <section className="flex flex-col gap-4">
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Label htmlFor="gris-api-key">API Key</Label>
                {detectedLabel && (
                  <Badge variant="info" className="font-mono text-[10px]">
                    Detected: {detectedLabel}
                  </Badge>
                )}
                {!detectedLabel && hasApiKey && (
                  <Badge variant="success" className="font-mono text-[10px]">
                    Keyring saved
                  </Badge>
                )}
              </div>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                onClick={() => fetchProviderModels(baseUrl, apiKey.trim() || undefined, false)}
                disabled={loadingModels || !baseUrl.trim()}
              >
                <SyncIcon size={12} className={loadingModels ? 'animate-spin' : ''} />
                <span>Fetch models</span>
              </Button>
            </div>
            <Input
              id="gris-api-key"
              type="password"
              value={apiKey}
              onChange={(e) => handleApiKeyChange(e.target.value)}
              placeholder={
                hasApiKey
                  ? '••••••••••••• (paste a new key to auto-detect & fetch models)'
                  : 'Paste OpenRouter (sk-or-...), Groq (gsk_...), Gemini (AIza...), or OpenAI key'
              }
              className="font-mono text-[12.5px]"
            />
            <p className="text-[11.5px] text-muted-foreground">
              Encrypted in Windows Credential Manager via OS Keyring. Local repo scanning &amp; PDF/MD export work free without any key.
            </p>
          </div>

          <div className="flex flex-col gap-1.5">
            <Label>Provider</Label>
            <div className="flex flex-wrap gap-1.5">
              {PROVIDERS.map((p) => (
                <Button
                  key={p.id}
                  type="button"
                  size="xs"
                  variant={provider === p.id ? 'default' : 'outline'}
                  onClick={() => handleSelectProvider(p.id)}
                >
                  {p.label}
                </Button>
              ))}
            </div>
            {provider === 'Custom' && (
              <Input
                value={baseUrl}
                onChange={(e) => setBaseUrl(e.target.value)}
                placeholder="https://api.example.com/v1"
                className="mt-1.5 font-mono text-[12px]"
              />
            )}
          </div>
        </section>

        <Separator />

        {/* 2. Model Picker with Search & Free Filter */}
        <section className="flex flex-col gap-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <Label htmlFor="gris-model-id">Model</Label>
            {models.length > 0 && (
              <SegmentedControl size="sm" role="radiogroup" aria-label="Filter models">
                <SegmentedControlItem
                  role="radio"
                  aria-checked={!freeOnly}
                  data-checked={!freeOnly ? '' : undefined}
                  onClick={() => setFreeOnly(false)}
                  className="font-mono text-[11px] tabular-nums sm:h-6"
                >
                  All ({models.length})
                </SegmentedControlItem>
                <SegmentedControlItem
                  role="radio"
                  aria-checked={freeOnly}
                  data-checked={freeOnly ? '' : undefined}
                  onClick={() => setFreeOnly(true)}
                  className="font-mono text-[11px] tabular-nums sm:h-6"
                >
                  Free ({freeCount})
                </SegmentedControlItem>
              </SegmentedControl>
            )}
          </div>

          <Input
            id="gris-model-id"
            value={modelId}
            onChange={(e) => setModelId(e.target.value)}
            placeholder="Select a model below or enter a model ID"
            className="font-mono text-[12px]"
          />

          {loadingModels ? (
            <div className="rounded-lg border border-border bg-card/60 px-3.5 py-3">
              <AgentThinking label="Fetching available models…" state="searching" compact />
            </div>
          ) : modelsError ? (
            <Alert variant="error">
              <AlertIcon size={14} />
              <AlertDescription className="text-[12px]">{modelsError}</AlertDescription>
            </Alert>
          ) : models.length > 0 ? (
            <div className="overflow-hidden rounded-lg border border-border bg-card">
              <div className="relative border-b border-border px-2.5 py-1.5">
                <SearchIcon
                  size={12.5}
                  className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground"
                />
                <input
                  type="text"
                  value={modelQuery}
                  onChange={(e) => setModelQuery(e.target.value)}
                  placeholder={freeOnly ? 'Filter free models…' : 'Search all available models…'}
                  className="w-full bg-transparent pl-6 pr-2 text-[12px] text-foreground placeholder:text-muted-foreground/60 focus:outline-none"
                />
              </div>
              <div className="max-h-[220px] divide-y divide-border/60 overflow-y-auto">
                {filteredModels.length === 0 ? (
                  <div className="px-3 py-6 text-center text-[12px] text-muted-foreground">
                    No models match your filter.
                  </div>
                ) : (
                  filteredModels.slice(0, 150).map((m) => {
                    const selected = modelId === m.id;
                    const ctx = formatContext(m.context_length);
                    return (
                      <button
                        key={m.id}
                        type="button"
                        onClick={() => setModelId(m.id)}
                        className={`flex w-full items-center justify-between gap-2 px-3 py-2 text-left transition-colors cursor-pointer ${
                          selected
                            ? 'bg-accent text-foreground'
                            : 'hover:bg-accent/50 text-foreground/90'
                        }`}
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="w-3.5 shrink-0">
                            {selected && <CheckIcon size={13} className="text-foreground" />}
                          </span>
                          <span className="truncate font-mono text-[11.5px]">{m.id}</span>
                        </div>
                        <div className="flex items-center gap-1.5 shrink-0">
                          {ctx && (
                            <span className="font-mono text-[10px] text-muted-foreground tabular-nums">
                              {ctx}
                            </span>
                          )}
                          {m.is_free && (
                            <Badge variant="success" className="px-1.5 py-0 text-[9.5px] font-mono">
                              Free
                            </Badge>
                          )}
                        </div>
                      </button>
                    );
                  })
                )}
              </div>
            </div>
          ) : null}
        </section>

        {/* 3. Optional GitHub Token & Save/Test Actions */}
        <section className="flex flex-col gap-3">
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center gap-2">
              <Label htmlFor="gris-gh-token">GitHub Token</Label>
              <span className="text-[11px] text-muted-foreground">(optional · private repos)</span>
              {hasGithubToken && (
                <Badge variant="success" className="font-mono text-[10px]">
                  Saved
                </Badge>
              )}
            </div>
            <Input
              id="gris-gh-token"
              type="password"
              value={githubToken}
              onChange={(e) => setGithubToken(e.target.value)}
              placeholder="ghp_..."
              className="font-mono text-[12px]"
            />
          </div>

          {testResult && (
            <Alert variant={testResult.ok ? 'success' : 'error'}>
              {testResult.ok ? <CheckIcon size={14} /> : <AlertIcon size={14} />}
              <AlertDescription className="text-[12px] break-words">
                {testResult.message}
              </AlertDescription>
            </Alert>
          )}

          <div className="flex items-center justify-between pt-1">
            <Button
              variant="outline"
              size="sm"
              onClick={handleTest}
              disabled={testing || !modelId.trim()}
            >
              <CpuIcon size={13} />
              <span>{testing ? 'Testing…' : 'Test Connection'}</span>
            </Button>

            <Button size="sm" onClick={handleSave} disabled={saving || !modelId.trim()}>
              {saved && <CheckIcon size={13} />}
              <span>{saved ? 'Saved' : saving ? 'Saving…' : 'Save Settings'}</span>
            </Button>
          </div>
        </section>

        <Separator />

        {/* 4. Local MCP Server (--mcp) */}
        <section className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="flex items-center gap-2">
                <span className="text-[13px] font-medium text-foreground">Local MCP Server</span>
                <Badge variant="info" className="font-mono text-[10px]">stdio · read-only</Badge>
              </div>
              <p className="mt-0.5 text-[12px] text-muted-foreground">
                Connect Cursor, Claude Desktop, or Windsurf directly to your local SQLite Code Graph using <code className="font-mono text-[11px]">--mcp</code>.
              </p>
            </div>
            <Button
              variant="outline"
              size="xs"
              onClick={async () => {
                const mcpConfig = JSON.stringify(
                  {
                    mcpServers: {
                      codeatlas: {
                        command: 'git-reverse-desktop.exe',
                        args: ['--mcp'],
                      },
                    },
                  },
                  null,
                  2,
                );
                await navigator.clipboard.writeText(mcpConfig).catch(() => {});
                setCopiedMcp(true);
                setTimeout(() => setCopiedMcp(false), 2000);
              }}
            >
              {copiedMcp ? <CheckIcon size={12} className="text-emerald-500" /> : <CopyIcon size={12} />}
              <span>{copiedMcp ? 'Copied MCP Config' : 'Copy MCP Config'}</span>
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {['list_indexed_repos', 'search_symbols', 'get_file_slice', 'get_neighbors', 'get_graph_summary'].map((tool) => (
              <Badge key={tool} variant="outline" className="font-mono text-[10px]">
                {tool}
              </Badge>
            ))}
          </div>
        </section>

        <Separator />

        {/* 5. Diagnostics & Onboarding */}
        <section className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="text-[13px] font-medium text-foreground">Diagnostics &amp; local logs</div>
              <p className="text-[12px] text-muted-foreground">
                Rotating local logs and runtime info for troubleshooting without sending telemetry.
              </p>
            </div>
            <div className="flex items-center gap-2">
              {onReplayTour && (
                <Button variant="outline" size="xs" onClick={onReplayTour}>
                  <InfoIcon size={12} />
                  <span>Replay tour</span>
                </Button>
              )}
              <Button
                variant="outline"
                size="xs"
                onClick={async () => {
                  const info = await ApiService.getDiagnostics().catch(() => null);
                  setDiagnostics(info);
                  if (info) {
                    const text = `GRIS v${info.app_version} (${info.os}/${info.arch})\nProvider: ${info.provider} | Model: ${info.model}\nSessions: ${info.total_sessions}\nDB: ${info.db_path}\nLogs: ${info.log_path}\n\n--- Recent Logs ---\n${info.recent_logs}`;
                    await navigator.clipboard.writeText(text).catch(() => {});
                    setCopiedDiag(true);
                    setTimeout(() => setCopiedDiag(false), 2000);
                  }
                }}
              >
                {copiedDiag ? <CheckIcon size={12} className="text-emerald-500" /> : <CopyIcon size={12} />}
                <span>{copiedDiag ? 'Copied diagnostics' : 'Copy diagnostics'}</span>
              </Button>
            </div>
          </div>
          {diagnostics && (
            <div className="rounded-lg border border-border bg-card/60 p-3 font-mono text-[11px] text-muted-foreground">
              <div>GRIS v{diagnostics.app_version} · {diagnostics.os}/{diagnostics.arch} · {diagnostics.total_sessions} sessions</div>
              <div className="mt-1 truncate">Log file: {diagnostics.log_path}</div>
            </div>
          )}
        </section>

        <Separator />

        {/* 5. Danger Zone */}
        <section className="flex flex-col gap-3 pb-4">
          <div className="flex flex-wrap items-center justify-between gap-4 rounded-lg border border-destructive/30 bg-destructive/4 px-4 py-3.5">
            <div>
              <div className="text-[13px] font-medium text-foreground">Reset local workspace</div>
              <p className="text-[12px] text-muted-foreground">
                Permanently remove all indexed SQLite sessions and blueprints.
              </p>
            </div>
            <Button variant="destructive" size="sm" onClick={() => setDeleteOpen(true)}>
              <TrashIcon size={13} />
              <span>Delete data</span>
            </Button>
          </div>
        </section>
      </div>

      {/* Confirmation Dialog */}
      <Dialog open={deleteOpen} onOpenChange={setDeleteOpen}>
        <DialogPopup>
          <DialogHeader>
            <DialogTitle>Delete local workspace?</DialogTitle>
            <DialogDescription>
              This permanently clears all stored sessions and blueprints from SQLite. Type{' '}
              <span className="font-mono font-semibold text-foreground">DELETE</span> to confirm.
            </DialogDescription>
          </DialogHeader>
          <div className="px-6 py-2">
            <Input
              value={confirmText}
              onChange={(e) => setConfirmText(e.target.value)}
              placeholder="DELETE"
              className="font-mono"
            />
          </div>
          <DialogFooter>
            <Button variant="outline" size="sm" onClick={() => setDeleteOpen(false)}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              size="sm"
              disabled={confirmText.trim() !== 'DELETE'}
              onClick={handleConfirmDelete}
            >
              Confirm delete
            </Button>
          </DialogFooter>
        </DialogPopup>
      </Dialog>
    </div>
  );
};
