'use client';
import React, { useEffect, useState } from 'react';
import {
  SearchIcon,
  GitBranchIcon,
  CommentDiscussionIcon,
  HistoryIcon,
  GearIcon,
  SlidersIcon,
  ChevronRightIcon,
} from '@primer/octicons-react';
import { ThinkingOrb, type OrbState } from 'thinking-orbs';
import { Separator } from '@/components/ui/separator';
import { Badge } from '@/components/ui/badge';
import { Progress, ProgressTrack, ProgressIndicator } from '@/components/ui/progress';
import { Button } from '@/components/ui/button';
import { ShimmerText } from '@/components/ui/agent-thinking';
import {
  Popover,
  PopoverTrigger,
  PopoverPopup,
  PopoverTitle,
  PopoverDescription,
} from '@/components/ui/popover';
import { cn } from '@/lib/utils';
import { ApiService, isTauriRuntime } from '../../lib/api';
import type { RepositoryAnalysis } from '../../types';

export interface SidebarBackgroundJob {
  running: boolean;
  targetLabel: string;
  phaseIndex: number;
  totalPhases: number;
  phaseLabel: string;
  orbState: OrbState;
  hasUnreadResult: boolean;
}

interface SidebarProps {
  activeTab: string;
  setActiveTab: (tab: string) => void;
  currentAnalysis: RepositoryAnalysis | null;
  backgroundJob?: SidebarBackgroundJob;
  onOpenSettings?: () => void;
}

const WORKSPACE_ITEMS = [
  { id: 'analyze', label: 'Analyze', icon: SearchIcon },
  { id: 'insights', label: 'Insights', icon: GitBranchIcon },
  { id: 'chat', label: 'Copilot', icon: CommentDiscussionIcon },
  { id: 'history', label: 'History', icon: HistoryIcon },
];

function formatRepoSlug(owner?: string, name?: string): string {
  const n = (name || '').trim();
  if (!n) return owner || '';
  if (n.includes('/')) return n;
  return owner ? `${owner}/${n}` : n;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeTab,
  setActiveTab,
  currentAnalysis,
  backgroundJob,
  onOpenSettings,
}) => {
  const [online, setOnline] = useState(false);
  const [dbSizeKb, setDbSizeKb] = useState<number | undefined>();
  const [sessionCount, setSessionCount] = useState<number | undefined>();
  const [modelId, setModelId] = useState('No model');
  const [preset, setPreset] = useState('Local');
  const inTauri = isTauriRuntime();

  useEffect(() => {
    const loadTelemetry = () => {
      ApiService.getHealth()
        .then((d: any) => {
          setOnline(true);
          if (typeof d.db_size_kb === 'number') setDbSizeKb(d.db_size_kb);
          if (typeof d.session_count === 'number') setSessionCount(d.session_count);
          else if (typeof d.total_sessions === 'number') setSessionCount(d.total_sessions);
        })
        .catch(() => setOnline(false));

      ApiService.getConfig()
        .then((c: any) => {
          if (c.model_id) setModelId(c.model_id);
          if (c.provider_preset) setPreset(c.provider_preset);
        })
        .catch(() => {});
    };

    loadTelemetry();
    const timer = setInterval(loadTelemetry, 25000);
    return () => clearInterval(timer);
  }, [activeTab]);

  const isBgRunning = Boolean(backgroundJob?.running);
  const progressPct = isBgRunning && backgroundJob
    ? Math.min(92, Math.round(((backgroundJob.phaseIndex + 0.65) / backgroundJob.totalPhases) * 100))
    : 0;

  return (
    <aside
      aria-label="Sidebar navigation"
      className="flex w-[220px] shrink-0 flex-col border-r border-border bg-sidebar overflow-hidden select-none"
    >
      <nav className="flex-1 overflow-y-auto px-2 py-2.5">
        <div className="flex flex-col gap-0.5">
          {WORKSPACE_ITEMS.map(({ id, label, icon: Icon }) => {
            const isActive = activeTab === id;
            const showAnalyzeSpinner = id === 'analyze' && isBgRunning;
            const showInsightsReady = id === 'insights' && Boolean(backgroundJob?.hasUnreadResult) && !isActive;

            return (
              <button
                key={id}
                type="button"
                data-tour={`nav-${id}`}
                onClick={() => setActiveTab(id)}
                aria-current={isActive ? 'page' : undefined}
                className={cn(
                  'group relative flex h-8 w-full items-center gap-2 rounded-md px-2 text-[12.5px] transition-all duration-150 active:scale-[0.98] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  isActive
                    ? 'bg-accent font-medium text-foreground shadow-2xs'
                    : 'font-normal text-muted-foreground hover:bg-accent/60 hover:text-foreground',
                )}
              >
                <span
                  className={cn(
                    'absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full transition-all duration-200',
                    isActive ? 'bg-foreground opacity-100 scale-y-100' : 'bg-transparent opacity-0 scale-y-50',
                  )}
                />
                {showAnalyzeSpinner && backgroundJob ? (
                  <span className="flex h-[14px] w-[14px] shrink-0 items-center justify-center overflow-hidden">
                    <span className="scale-[0.72] origin-center">
                      <ThinkingOrb state={backgroundJob.orbState} size={20} theme="auto" />
                    </span>
                  </span>
                ) : (
                  <Icon
                    size={14}
                    className={cn(
                      'shrink-0 transition-transform duration-150 group-hover:scale-105',
                      isActive ? 'text-foreground' : 'text-muted-foreground/80 group-hover:text-foreground',
                    )}
                  />
                )}
                <span className="flex-1 text-left">{label}</span>

                {showAnalyzeSpinner && backgroundJob && (
                  <Badge variant="secondary" className="font-mono text-[10px] px-1.5 py-0 tabular-nums">
                    {String(backgroundJob.phaseIndex + 1).padStart(2, '0')}/{String(backgroundJob.totalPhases).padStart(2, '0')}
                  </Badge>
                )}

                {showInsightsReady && (
                  <span
                    className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500 animate-pulse"
                    title="Analysis complete — click to view Insights"
                  />
                )}
              </button>
            );
          })}
        </div>

        <Separator className="my-2.5" />

        <button
          type="button"
          data-tour="nav-settings"
          onClick={() => setActiveTab('settings')}
          aria-current={activeTab === 'settings' ? 'page' : undefined}
          className={cn(
            'group relative flex h-8 w-full items-center gap-2 rounded-md px-2 text-[12.5px] transition-all duration-150 active:scale-[0.98] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring',
            activeTab === 'settings'
              ? 'bg-accent font-medium text-foreground shadow-2xs'
              : 'font-normal text-muted-foreground hover:bg-accent/60 hover:text-foreground',
          )}
        >
          <span
            className={cn(
              'absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full transition-all duration-200',
              activeTab === 'settings' ? 'bg-foreground opacity-100 scale-y-100' : 'bg-transparent opacity-0 scale-y-50',
            )}
          />
          <GearIcon
            size={14}
            className={cn(
              'shrink-0 transition-transform duration-200 group-hover:rotate-45',
              activeTab === 'settings'
                ? 'text-foreground'
                : 'text-muted-foreground/80 group-hover:text-foreground',
            )}
          />
          <span className="flex-1 text-left">Settings</span>
        </button>

        {/* Live Background Task Card */}
        {isBgRunning && backgroundJob && (
          <>
            <Separator className="my-2.5" />
            <div className="px-2 pb-1.5 flex items-center justify-between text-[10.5px] font-medium text-muted-foreground/75">
              <span>Running in background</span>
              <Badge variant="secondary" className="font-mono text-[10px] px-1.5 py-0 tabular-nums">
                {String(backgroundJob.phaseIndex + 1).padStart(2, '0')}/{String(backgroundJob.totalPhases).padStart(2, '0')}
              </Badge>
            </div>
            <button
              type="button"
              onClick={() => setActiveTab('analyze')}
              className="w-full rounded-md border border-border bg-background/85 px-2.5 py-2 text-left transition-all duration-150 hover:bg-accent/50 active:scale-[0.98] cursor-pointer gris-rise"
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="shrink-0">
                  <ThinkingOrb state={backgroundJob.orbState} size={20} theme="auto" />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="truncate font-mono text-[11px] font-medium text-foreground">
                    {backgroundJob.targetLabel}
                  </div>
                  <ShimmerText className="block truncate text-[10.5px]">
                    {backgroundJob.phaseLabel}
                  </ShimmerText>
                </div>
              </div>
              <Progress value={progressPct} className="mt-2 gap-0">
                <ProgressTrack className="h-1">
                  <ProgressIndicator />
                </ProgressTrack>
              </Progress>
            </button>
          </>
        )}

        {currentAnalysis && (
          <>
            <Separator className="my-2.5" />
            <div className="px-2 pb-1.5 text-[10.5px] font-medium text-muted-foreground/75">
              Loaded repository
            </div>
            <button
              type="button"
              onClick={() => setActiveTab('insights')}
              className="w-full rounded-md border border-border bg-background/70 px-2.5 py-2 text-left transition-all duration-150 hover:bg-accent/50 active:scale-[0.98] cursor-pointer"
            >
              <div className="truncate font-mono text-[11.5px] font-medium text-foreground">
                {formatRepoSlug(currentAnalysis.owner, currentAnalysis.name)}
              </div>
              <div className="mt-1 flex items-center gap-1.5 font-mono text-[10.5px] text-muted-foreground tabular-nums">
                <span>{currentAnalysis.primaryLanguage}</span>
                <span className="text-muted-foreground/40">·</span>
                <span>{currentAnalysis.fileCount} files</span>
              </div>
            </button>
          </>
        )}
      </nav>

      {/* Compact Runtime & Model Popover */}
      <div className="shrink-0 border-t border-border p-2">
        <Popover>
          <PopoverTrigger
            className="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-accent/60 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring"
            aria-label="Runtime and model status"
          >
            <div className="flex items-center gap-2 min-w-0">
              <span
                className={cn(
                  'h-1.5 w-1.5 shrink-0 rounded-full',
                  isBgRunning ? 'bg-blue-500 animate-pulse' : online ? 'bg-emerald-500' : 'bg-amber-500',
                )}
              />
              <div className="min-w-0">
                <div className="truncate font-mono text-[11.5px] font-medium text-foreground">
                  {modelId}
                </div>
                <div className="truncate font-mono text-[10px] text-muted-foreground tabular-nums">
                  {isBgRunning ? 'Analyzing…' : online ? (inTauri ? 'Rust engine' : 'Connected') : 'Connecting'}
                  {sessionCount !== undefined ? ` · ${sessionCount} sessions` : ''}
                </div>
              </div>
            </div>
            <ChevronRightIcon size={12} className="shrink-0 text-muted-foreground/60" />
          </PopoverTrigger>

          <PopoverPopup side="right" align="end" sideOffset={8} className="w-[248px]">
            <PopoverTitle className="text-[13px]">Local runtime</PopoverTitle>
            <PopoverDescription className="text-[11.5px]">
              Embedded Rust engine and active model configuration.
            </PopoverDescription>

            <Separator className="my-3" />

            <div className="flex flex-col gap-2 font-mono text-[11px] tabular-nums">
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Engine</span>
                <span className="flex items-center gap-1.5 text-foreground">
                  <span
                    className={cn(
                      'h-1.5 w-1.5 rounded-full',
                      online ? 'bg-emerald-500' : 'bg-amber-500',
                    )}
                  />
                  {online ? (inTauri ? 'Rust · Tauri' : 'Online') : 'Connecting'}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Database</span>
                <span className="text-foreground">
                  {dbSizeKb !== undefined ? `SQLite · ${dbSizeKb} KB` : 'SQLite'}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Indexed</span>
                <span className="text-foreground">
                  {sessionCount !== undefined ? `${sessionCount} sessions` : '—'}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Provider</span>
                <span className="text-foreground">{preset}</span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted-foreground">Model</span>
                <span className="truncate max-w-[140px] text-foreground">{modelId}</span>
              </div>
            </div>

            {onOpenSettings && (
              <>
                <Separator className="my-3" />
                <Button
                  variant="outline"
                  size="xs"
                  className="w-full justify-center"
                  onClick={onOpenSettings}
                >
                  <SlidersIcon size={12} />
                  <span>Open Settings</span>
                </Button>
              </>
            )}
          </PopoverPopup>
        </Popover>
      </div>
    </aside>
  );
};
