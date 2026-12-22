'use client';
import React, { useState, useRef, useEffect } from 'react';
import {
  ArrowUpIcon,
  ArrowUpRightIcon,
  AlertIcon,
  FileDirectoryIcon,
  KeyIcon,
  XIcon,
  ShieldCheckIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Alert, AlertDescription } from '@/components/ui/alert';
import {
  Composer,
  ComposerInput,
  ComposerActions,
  ComposerActionGroup,
  ComposerSubmit,
  getComposerText,
  type ComposerValue,
} from '@/components/ui/composer';
import { AgentThinking, type ThinkingStep } from '@/components/ui/agent-thinking';
import type { OrbState } from 'thinking-orbs';
import { ApiService } from '../../lib/api';

export type AnalysisMode = 'offline' | 'blueprint';
export type TokenBudget = 8000 | 32000 | 128000;

export interface AnalysisLogEntry {
  time: string;
  level: 'info' | 'ok' | 'warn' | 'err';
  text: string;
}

interface HeroProps {
  hasApiKey?: boolean;
  providerPreset?: string;
  composerText: string;
  onComposerTextChange: (next: string) => void;
  mode: AnalysisMode;
  onModeChange: (next: AnalysisMode) => void;
  tokenBudget: TokenBudget;
  onTokenBudgetChange: (next: TokenBudget) => void;
  running: boolean;
  phaseIdx: number;
  startedAt?: number;
  error: string | null;
  logs: AnalysisLogEntry[];
  onRunAnalysis: (target: string) => void;
  onOpenSettings?: () => void;
}

const QUICK_REPOS = [
  { slug: 'tauri-apps/tauri', url: 'https://github.com/tauri-apps/tauri', note: 'Rust · Desktop' },
  { slug: 'cosscom/ui', url: 'https://github.com/cosscom/ui', note: 'TypeScript · UI' },
  { slug: 'pallets/flask', url: 'https://github.com/pallets/flask', note: 'Python · Web' },
];

const MODES: { id: AnalysisMode; label: string; title: string }[] = [
  { id: 'offline', label: 'Offline Audit', title: '100% free local scan, zero LLM calls' },
  { id: 'blueprint', label: 'AI Blueprint', title: 'Redacted digest + LLM architecture synthesis' },
];

const BUDGETS: { value: TokenBudget; label: string }[] = [
  { value: 8000, label: '8k' },
  { value: 32000, label: '32k' },
  { value: 128000, label: '128k' },
];

const THINKING_PHASES: { label: string; state: OrbState }[] = [
  { label: 'Ingesting repository source…', state: 'searching' },
  { label: 'Scanning files and redacting secrets locally…', state: 'solving' },
  { label: 'Synthesizing architecture blueprint…', state: 'weaving' },
];

function toComposerValue(text: string): ComposerValue {
  return text ? [{ type: 'text', text }] : [];
}

export const AnalyzePane: React.FC<HeroProps> = ({
  hasApiKey = true,
  providerPreset = 'OpenAI',
  composerText,
  onComposerTextChange,
  mode,
  onModeChange,
  tokenBudget,
  onTokenBudgetChange,
  running,
  phaseIdx,
  startedAt,
  error,
  logs,
  onRunAnalysis,
  onOpenSettings,
}) => {
  const [composerValue, setComposerValue] = useState<ComposerValue>(() =>
    toComposerValue(composerText),
  );
  const [isDragging, setIsDragging] = useState(false);
  const [bannerDismissed, setBannerDismissed] = useState(false);
  const logEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const current = getComposerText(composerValue);
    if (current !== composerText) {
      setComposerValue(toComposerValue(composerText));
    }
  }, [composerText]);

  useEffect(() => {
    logEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [logs]);

  useEffect(() => {
    const onDragState = (e: Event) => {
      setIsDragging(Boolean((e as CustomEvent<boolean>).detail));
    };
    window.addEventListener('gris:drag-state', onDragState);
    return () => window.removeEventListener('gris:drag-state', onDragState);
  }, []);

  const handlePickLocalFolder = async () => {
    if (running) return;
    try {
      const folder = await ApiService.pickLocalFolder();
      if (folder) {
        onComposerTextChange(folder);
        onRunAnalysis(folder);
      }
    } catch {}
  };

  const showOnboardingBanner = !hasApiKey && providerPreset !== 'Ollama' && !bannerDismissed;
  const activePhase = THINKING_PHASES[phaseIdx] || THINKING_PHASES[0];
  const thinkingSteps: ThinkingStep[] = THINKING_PHASES.map((p, idx) => ({
    label: p.label.replace('…', ''),
    status: idx < phaseIdx ? 'complete' : idx === phaseIdx ? 'active' : 'pending',
  }));

  return (
    <div className="relative flex flex-1 flex-col overflow-hidden bg-background">
      {/* Native Drag-and-Drop Overlay */}
      {isDragging && (
        <div className="pointer-events-none absolute inset-3 z-30 flex flex-col items-center justify-center rounded-xl border-2 border-dashed border-foreground/40 bg-background/90 backdrop-blur-xs">
          <FileDirectoryIcon size={28} className="mb-2 text-foreground" />
          <p className="text-[14px] font-medium text-foreground">
            Drop a local repository folder
          </p>
          <p className="mt-0.5 text-[12px] text-muted-foreground">
            Scans offline in Rust · respects .gitignore · redacts secrets locally
          </p>
        </div>
      )}

      {/* Scrollable Content Area */}
      <div className="flex-1 overflow-y-auto px-6 py-8">
        <div className="mx-auto flex w-full max-w-[740px] flex-col gris-rise">
          {/* Progressive, Value-First Onboarding Strip */}
          {showOnboardingBanner && (
            <div className="mb-5 flex items-center justify-between gap-3 rounded-lg border border-border bg-card/70 px-3.5 py-2.5">
              <div className="flex min-w-0 items-center gap-2.5 text-[12.5px]">
                <ShieldCheckIcon size={15} className="shrink-0 text-emerald-500" />
                <span className="text-muted-foreground">
                  <span className="font-medium text-foreground">Offline Audit ready.</span>{' '}
                  Local scans & secret redaction are free. Add a free OpenRouter or Groq key to unlock AI Blueprint & Copilot.
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {onOpenSettings && (
                  <Button size="xs" variant="secondary" onClick={onOpenSettings}>
                    <KeyIcon size={12} />
                    <span>Connect key</span>
                  </Button>
                )}
                <Button
                  size="icon-xs"
                  variant="ghost"
                  aria-label="Dismiss readiness notice"
                  onClick={() => setBannerDismissed(true)}
                >
                  <XIcon size={12} />
                </Button>
              </div>
            </div>
          )}

          {/* Workbench Title */}
          <div className="mb-6">
            <h1 className="text-[19px] font-semibold tracking-tight text-foreground">
              Analyze repository
            </h1>
            <p className="mt-1 text-[13px] text-muted-foreground">
              Ingest a GitHub URL or drop a local folder—redacts credentials offline, audits dependencies, and slices context to your token budget.
            </p>
          </div>

          {/* One-Click Sample Targets */}
          <div data-tour="sample-targets">
            <div className="mb-2 flex items-center justify-between text-[11px] font-medium text-muted-foreground">
              <span>Quick start — click to analyze</span>
              <span className="font-mono text-[10.5px] opacity-75">or drop a local folder</span>
            </div>
            <div className="divide-y divide-border rounded-lg border border-border bg-card/50">
              {QUICK_REPOS.map((item) => (
                <button
                  key={item.slug}
                  type="button"
                  onClick={() => {
                    onComposerTextChange(item.url);
                    onRunAnalysis(item.url);
                  }}
                  disabled={running}
                  className="group flex w-full items-center justify-between px-3.5 py-2.5 text-left transition-all duration-150 hover:bg-accent/50 active:scale-[0.995] cursor-pointer disabled:opacity-50"
                >
                  <span className="font-mono text-[12.5px] text-foreground">
                    {item.slug}
                  </span>
                  <span className="flex items-center gap-2 text-[11.5px] text-muted-foreground">
                    <span>{item.note}</span>
                    <ArrowUpRightIcon
                      size={13}
                      className="opacity-40 transition-opacity group-hover:opacity-100"
                    />
                  </span>
                </button>
              ))}
            </div>
          </div>

          {/* Numbered Agent UI Thinking Animation */}
          {running && (
            <AgentThinking
              label={activePhase.label}
              state={activePhase.state}
              steps={thinkingSteps}
              startedAt={startedAt}
              className="mt-5"
            />
          )}

          {error && (
            <Alert variant="error" className="mt-4">
              <AlertIcon size={14} />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}

          {/* Pipeline Stream */}
          {logs.length > 0 && (
            <div className="mt-5 overflow-hidden rounded-lg border border-border">
              <div className="flex items-center justify-between border-b border-border bg-muted/40 px-3.5 py-2">
                <span className="font-mono text-[11px] font-medium text-foreground">
                  Pipeline output
                </span>
                <span className="flex items-center gap-1.5 font-mono text-[10.5px] text-muted-foreground">
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      running
                        ? 'bg-blue-500 animate-pulse'
                        : error
                          ? 'bg-destructive'
                          : 'bg-emerald-500'
                    }`}
                  />
                  <span>{running ? 'running' : error ? 'failed' : 'complete'}</span>
                </span>
              </div>
              <div
                className="max-h-[210px] overflow-y-auto px-3.5 py-3 font-mono text-[11.5px] leading-relaxed tabular-nums"
                style={{ background: 'var(--gris-terminal-bg)', color: 'var(--gris-terminal-fg)' }}
              >
                {logs.map((entry, idx) => (
                  <div key={idx} className="flex gap-3">
                    <span className="shrink-0 text-zinc-500">{entry.time}</span>
                    <span
                      className={
                        entry.level === 'ok'
                          ? 'text-emerald-400'
                          : entry.level === 'err'
                            ? 'text-red-400'
                            : entry.level === 'warn'
                              ? 'text-amber-400'
                              : 'text-zinc-300'
                      }
                    >
                      {entry.text}
                    </span>
                  </div>
                ))}
                <div ref={logEndRef} />
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Bottom-Pinned Official coss UI Composer */}
      <div className="px-6 pb-5 pt-2">
        <div className="mx-auto max-w-[740px]" data-tour="analyze-composer">
          <Composer
            value={composerValue}
            onValueChange={(val) => {
              setComposerValue(val);
              onComposerTextChange(getComposerText(val));
            }}
            onSubmit={(val) => {
              const target = getComposerText(val).trim();
              if (target) onRunAnalysis(target);
            }}
            submitDisabled={running}
            disabled={running}
            submitOnEnter="desktop"
          >
            <ComposerInput
              aria-label="GitHub repository URL or local folder path"
              placeholder="https://github.com/owner/repo or C:\path\to\local-repo"
              className="font-mono text-[13px]"
              render={<textarea rows={1} />}
            />
            <ComposerActions>
              <ComposerActionGroup>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  onClick={handlePickLocalFolder}
                  disabled={running}
                  data-tour="local-folder-btn"
                  title="Pick a local repository folder (Ctrl+O)"
                >
                  <FileDirectoryIcon size={13} />
                  <span>Local folder</span>
                </Button>
                <div className="mx-0.5 h-3.5 w-px bg-border" />
                {MODES.map((m) => (
                  <Button
                    key={m.id}
                    type="button"
                    size="xs"
                    variant={mode === m.id ? 'secondary' : 'ghost'}
                    onClick={() => onModeChange(m.id)}
                    disabled={running}
                    title={m.title}
                    className={
                      mode === m.id
                        ? 'font-medium text-foreground'
                        : 'font-normal text-muted-foreground'
                    }
                  >
                    {m.label}
                  </Button>
                ))}
              </ComposerActionGroup>
              <ComposerActionGroup align="end">
                <div
                  className="hidden sm:flex items-center gap-0.5 rounded-md border border-border bg-muted/30 p-0.5"
                  title="Token budget slicer (keeps digest within free-tier context limits)"
                >
                  {BUDGETS.map((b) => (
                    <button
                      key={b.value}
                      type="button"
                      disabled={running}
                      onClick={() => onTokenBudgetChange(b.value)}
                      className={`rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors cursor-pointer ${
                        tokenBudget === b.value
                          ? 'bg-background font-medium text-foreground shadow-2xs'
                          : 'text-muted-foreground hover:text-foreground'
                      }`}
                    >
                      {b.label}
                    </button>
                  ))}
                </div>
                <ComposerSubmit
                  render={
                    <Button
                      size="icon-sm"
                      aria-label="Analyze repository"
                      disabled={running}
                    >
                      <ArrowUpIcon size={14} />
                    </Button>
                  }
                />
              </ComposerActionGroup>
            </ComposerActions>
          </Composer>
        </div>
      </div>
    </div>
  );
};
