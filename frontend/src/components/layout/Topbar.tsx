'use client';
import React, { useState } from 'react';
import {
  ChevronRightIcon,
  DashIcon,
  ScreenFullIcon,
  ScreenNormalIcon,
  XIcon,
  SunIcon,
  MoonIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { GrisLogo } from '@/components/ui/gris-logo';

interface TopbarProps {
  activeTab: string;
  repoName?: string;
  theme?: 'light' | 'dark';
  onToggleTheme?: () => void;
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
}) => {
  const [maximized, setMaximized] = useState(false);
  const desktopBridge = typeof window !== 'undefined' ? (window as any).grisDesktop : null;

  const handleMinimize = () => {
    if (desktopBridge?.minimize) {
      desktopBridge.minimize();
    } else if (typeof window !== 'undefined') {
      (document.activeElement as HTMLElement)?.blur();
    }
  };

  const handleMaximize = () => {
    if (desktopBridge?.toggleMaximize) {
      desktopBridge.toggleMaximize();
      setMaximized((prev) => !prev);
      return;
    }
    if (typeof window !== 'undefined') {
      if (!document.fullscreenElement) {
        document.documentElement.requestFullscreen().catch(() => {});
        setMaximized(true);
      } else {
        document.exitFullscreen().catch(() => {});
        setMaximized(false);
      }
    }
  };

  const handleClose = () => {
    if (desktopBridge?.close) {
      desktopBridge.close();
    } else if (typeof window !== 'undefined') {
      try { window.close(); } catch {}
    }
  };

  return (
    <header className="gris-drag-region col-span-full flex h-10 items-center justify-between border-b border-border bg-background px-3 select-none">
      {/* Left: Brand Mark & Breadcrumb */}
      <div className="flex items-center gap-2 min-w-0">
        <div className="flex items-center gap-2 pr-1">
          <GrisLogo size={18} />
          <span className="text-[12.5px] font-semibold tracking-tight text-foreground">
            GRIS
          </span>
        </div>

        <ChevronRightIcon size={12} className="shrink-0 text-muted-foreground/45" />
        <span className="text-[12px] font-medium text-foreground">
          {TAB_LABELS[activeTab] || activeTab}
        </span>

        {repoName && (
          <>
            <ChevronRightIcon size={12} className="shrink-0 text-muted-foreground/45" />
            <span className="max-w-[240px] truncate font-mono text-[11.5px] text-muted-foreground">
              {repoName}
            </span>
          </>
        )}
      </div>

      {/* Right: Theme Toggle & Native Window Controls */}
      <div className="gris-no-drag flex items-center gap-1">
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

        <div className="ml-1 flex items-center border-l border-border pl-1">
          <button
            type="button"
            onClick={handleMinimize}
            className="inline-flex h-6.5 w-7 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
            title="Minimize"
          >
            <DashIcon size={12} />
          </button>
          <button
            type="button"
            onClick={handleMaximize}
            className="inline-flex h-6.5 w-7 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
            title={maximized ? 'Restore' : 'Maximize'}
          >
            {maximized ? <ScreenNormalIcon size={11} /> : <ScreenFullIcon size={11} />}
          </button>
          <button
            type="button"
            onClick={handleClose}
            className="inline-flex h-6.5 w-7 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-destructive hover:text-white cursor-pointer"
            title="Close"
          >
            <XIcon size={12} />
          </button>
        </div>
      </div>
    </header>
  );
};
