'use client';
import React, { useEffect, useState } from 'react';
import {
  ChevronRightIcon,
  DashIcon,
  ScreenFullIcon,
  ScreenNormalIcon,
  XIcon,
  SunIcon,
  MoonIcon,
  SlidersIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import { GrisLogo } from '@/components/ui/gris-logo';
import {
  Popover,
  PopoverTrigger,
  PopoverPopup,
  PopoverTitle,
  PopoverDescription,
} from '@/components/ui/popover';
import { cn } from '@/lib/utils';
import { ApiService, isTauriRuntime, tauriInvoke } from '@/lib/api';
import { UpdateNotifier } from './UpdateNotifier';

interface TopbarProps {
  activeTab: string;
  repoName?: string;
  theme?: 'light' | 'dark';
  onToggleTheme?: () => void;
  onOpenSettings?: () => void;
  onOpenInsights?: () => void;
}

const TAB_LABELS: Record<string, string> = {
  analyze: 'Analyze',
  insights: 'Insights',
  chat: 'Copilot',
  history: 'History',
  settings: 'Settings',
};

export const Topbar: React.FC<TopbarProps> = ({
  activeTab,
  repoName,
  theme = 'dark',
  onToggleTheme,
  onOpenSettings,
  onOpenInsights,
}) => {
  const [maximized, setMaximized] = useState(false);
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

  const handleMinimize = async () => {
    if (isTauriRuntime()) {
      await tauriInvoke('cmd_window_minimize').catch(() => {});
      return;
    }
    (window as any).grisDesktop?.minimize?.();
  };

  const handleMaximize = async () => {
    if (isTauriRuntime()) {
      const next = await tauriInvoke<boolean>('cmd_window_toggle_maximize').catch(() => !maximized);
      setMaximized(Boolean(next));
      return;
    }
    const bridge = (window as any).grisDesktop;
    if (bridge?.toggleMaximize) {
      bridge.toggleMaximize();
      setMaximized((prev) => !prev);
      return;
    }
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(() => {});
      setMaximized(true);
    } else {
      document.exitFullscreen().catch(() => {});
      setMaximized(false);
    }
  };

  const handleClose = async () => {
    if (isTauriRuntime()) {
      await tauriInvoke('cmd_window_close').catch(() => {});
      return;
    }
    const bridge = (window as any).grisDesktop;
    if (bridge?.close) {
      bridge.close();
      return;
    }
    try { window.close(); } catch {}
  };

  const handleDragStart = (e: React.MouseEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest('.gris-no-drag')) return;
    if (e.detail === 2) {
      handleMaximize();
      return;
    }
    if (isTauriRuntime()) {
      tauriInvoke('cmd_window_start_dragging').catch(() => {});
    }
  };

  return (
    <header
      onMouseDown={handleDragStart}
      className="gris-drag-region flex h-10 shrink-0 items-center justify-between border-b border-border/70 bg-background/85 backdrop-blur-md px-3 select-none"
    >
      {/* Left: Brand Mark & Breadcrumb */}
      <div className="flex items-center gap-2 min-w-0">
        <div className="flex items-center gap-2 pr-1">
          <GrisLogo size={18} />
          <span className="text-[12.5px] font-semibold tracking-tight text-foreground">
            CodeAtlas
          </span>
        </div>

        <ChevronRightIcon size={12} className="shrink-0 text-muted-foreground/45" />
        <span className="text-[12px] font-medium text-foreground">
          {TAB_LABELS[activeTab] || activeTab}
        </span>

        {repoName && (
          <>
            <ChevronRightIcon size={12} className="shrink-0 text-muted-foreground/45" />
            <button
              type="button"
              onClick={onOpenInsights}
              className="gris-no-drag max-w-[240px] truncate rounded px-1.5 py-0.5 font-mono text-[11.5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
              title={`Open Insights for ${repoName}`}
            >
              {repoName}
            </button>
          </>
        )}
      </div>

      {/* Right: Update Notifier, Runtime Telemetry Pill, Theme Toggle & Native Window Controls */}
      <div className="gris-no-drag flex items-center gap-1.5">
        <UpdateNotifier />
        <Popover>
          <PopoverTrigger
            className="hidden sm:inline-flex h-6.5 items-center gap-1.5 rounded-full border border-border/80 bg-muted/40 px-2.5 font-mono text-[10.5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring"
            aria-label="Runtime and model status"
          >
            <span
              className={cn(
                'h-1.5 w-1.5 shrink-0 rounded-full',
                online ? 'bg-emerald-500' : 'bg-amber-500',
              )}
            />
            <span className="max-w-[140px] truncate text-foreground/90">{modelId}</span>
            {sessionCount !== undefined && (
              <span className="hidden md:inline opacity-65 tabular-nums">· {sessionCount}</span>
            )}
          </PopoverTrigger>

          <PopoverPopup side="bottom" align="end" sideOffset={8} className="w-[248px]">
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
                  <span>Configure engine</span>
                </Button>
              </>
            )}
          </PopoverPopup>
        </Popover>

        {onToggleTheme && (
          <Button
            variant="ghost"
            size="icon-xs"
            onClick={onToggleTheme}
            className="h-6.5 w-6.5 text-muted-foreground hover:text-foreground"
            aria-label="Toggle color theme"
            title={theme === 'light' ? 'Switch to dark mode' : 'Switch to light mode'}
          >
            {theme === 'light' ? <MoonIcon size={13} /> : <SunIcon size={13} />}
          </Button>
        )}

        <div className="ml-0.5 flex items-center border-l border-border pl-1">
          <button
            type="button"
            onClick={handleMinimize}
            className="inline-flex h-6.5 w-7 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
            aria-label="Minimize window"
            title="Minimize"
          >
            <DashIcon size={12} />
          </button>
          <button
            type="button"
            onClick={handleMaximize}
            className="inline-flex h-6.5 w-7 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
            aria-label={maximized ? 'Restore window' : 'Maximize window'}
            title={maximized ? 'Restore' : 'Maximize'}
          >
            {maximized ? <ScreenNormalIcon size={11} /> : <ScreenFullIcon size={11} />}
          </button>
          <button
            type="button"
            onClick={handleClose}
            className="inline-flex h-6.5 w-7 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-destructive hover:text-white cursor-pointer"
            aria-label="Close window"
            title="Close"
          >
            <XIcon size={12} />
          </button>
        </div>
      </div>
    </header>
  );
};
