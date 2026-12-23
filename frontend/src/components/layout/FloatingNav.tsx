'use client';
import React from 'react';
import {
  SearchIcon,
  GitBranchIcon,
  CommentDiscussionIcon,
  HistoryIcon,
  GearIcon,
} from '@primer/octicons-react';
import { ThinkingOrb } from 'thinking-orbs';
import { Badge } from '@/components/ui/badge';
import { ShimmerText } from '@/components/ui/agent-thinking';
import { cn } from '@/lib/utils';
import type { SidebarBackgroundJob } from './Sidebar';

interface FloatingNavProps {
  activeTab: string;
  setActiveTab: (tab: string) => void;
  backgroundJob?: SidebarBackgroundJob;
}

const PRIMARY_ITEMS = [
  { id: 'analyze', label: 'Analyze', icon: SearchIcon },
  { id: 'insights', label: 'Insights', icon: GitBranchIcon },
  { id: 'chat', label: 'Copilot', icon: CommentDiscussionIcon },
  { id: 'history', label: 'History', icon: HistoryIcon },
];

export const FloatingNav: React.FC<FloatingNavProps> = ({
  activeTab,
  setActiveTab,
  backgroundJob,
}) => {
  const isBgRunning = Boolean(backgroundJob?.running);

  return (
    <div className="relative z-30 flex shrink-0 items-center justify-center gap-2.5 px-4 pt-2.5 pb-2 select-none">
      {/* Centered Floating Glassmorphism Navigation Pill */}
      <nav
        aria-label="Primary navigation"
        className={cn(
          'flex items-center gap-1 rounded-full px-1.5 py-1 transition-all duration-200',
          'border border-black/[0.09] bg-background/70 backdrop-blur-xl backdrop-saturate-150',
          'shadow-[0_8px_28px_-6px_rgba(0,0,0,0.10),0_2px_6px_-2px_rgba(0,0,0,0.05)] ring-1 ring-white/60',
          'dark:border-white/[0.12] dark:bg-zinc-900/65 dark:shadow-[0_10px_32px_-6px_rgba(0,0,0,0.55)] dark:ring-white/[0.06]',
        )}
      >
        {PRIMARY_ITEMS.map(({ id, label, icon: Icon }) => {
          const isActive = activeTab === id;
          const showAnalyzeOrb = id === 'analyze' && isBgRunning && backgroundJob;
          const showInsightsReady =
            id === 'insights' && Boolean(backgroundJob?.hasUnreadResult) && !isActive;

          return (
            <button
              key={id}
              type="button"
              data-tour={`nav-${id}`}
              onClick={() => setActiveTab(id)}
              aria-current={isActive ? 'page' : undefined}
              className={cn(
                'group relative flex h-8 items-center gap-1.5 rounded-full px-3.5 text-[12.5px] transition-all duration-200 active:scale-[0.97] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring',
                isActive
                  ? 'bg-foreground text-background font-medium shadow-xs'
                  : 'font-normal text-muted-foreground hover:bg-accent/70 hover:text-foreground',
              )}
            >
              {showAnalyzeOrb ? (
                <span className="flex h-[14px] w-[14px] shrink-0 items-center justify-center overflow-hidden">
                  <span className="scale-[0.72] origin-center">
                    <ThinkingOrb state={backgroundJob.orbState} size={20} theme="auto" />
                  </span>
                </span>
              ) : (
                <Icon
                  size={13.5}
                  className={cn(
                    'shrink-0 transition-transform duration-150 group-hover:scale-105',
                    isActive
                      ? 'text-background'
                      : 'text-muted-foreground/85 group-hover:text-foreground',
                  )}
                />
              )}
              <span>{label}</span>

              {showAnalyzeOrb && (
                <Badge
                  variant={isActive ? 'outline' : 'secondary'}
                  className={cn(
                    'ml-0.5 px-1.5 py-0 font-mono text-[9.5px] tabular-nums',
                    isActive && 'border-background/30 text-background',
                  )}
                >
                  {String(backgroundJob.phaseIndex + 1).padStart(2, '0')}/
                  {String(backgroundJob.totalPhases).padStart(2, '0')}
                </Badge>
              )}

              {showInsightsReady && (
                <span
                  className="ml-0.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500 animate-pulse"
                  title="Analysis complete — click to view Insights"
                />
              )}
            </button>
          );
        })}

        <span className="mx-1 h-4 w-px bg-border/80" aria-hidden="true" />

        <button
          type="button"
          data-tour="nav-settings"
          onClick={() => setActiveTab('settings')}
          aria-current={activeTab === 'settings' ? 'page' : undefined}
          className={cn(
            'group relative flex h-8 items-center gap-1.5 rounded-full px-3.5 text-[12.5px] transition-all duration-200 active:scale-[0.97] cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring',
            activeTab === 'settings'
              ? 'bg-foreground text-background font-medium shadow-xs'
              : 'font-normal text-muted-foreground hover:bg-accent/70 hover:text-foreground',
          )}
        >
          <GearIcon
            size={13.5}
            className={cn(
              'shrink-0 transition-transform duration-200 group-hover:rotate-45',
              activeTab === 'settings'
                ? 'text-background'
                : 'text-muted-foreground/85 group-hover:text-foreground',
            )}
          />
          <span>Settings</span>
        </button>
      </nav>

      {/* Compact Floating Background Task Pill (only while scanning off the Analyze tab) */}
      {isBgRunning && backgroundJob && activeTab !== 'analyze' && (
        <button
          type="button"
          onClick={() => setActiveTab('analyze')}
          title={`Background scan: ${backgroundJob.targetLabel} — ${backgroundJob.phaseLabel}`}
          className={cn(
            'hidden md:flex h-9 items-center gap-2 rounded-full px-3 text-left transition-all duration-200 active:scale-[0.98] cursor-pointer gris-rise',
            'border border-black/[0.09] bg-background/70 backdrop-blur-xl shadow-sm',
            'dark:border-white/[0.12] dark:bg-zinc-900/65 hover:bg-accent/70',
          )}
        >
          <span className="flex h-4 w-4 shrink-0 items-center justify-center overflow-hidden">
            <span className="scale-[0.8] origin-center">
              <ThinkingOrb state={backgroundJob.orbState} size={20} theme="auto" />
            </span>
          </span>
          <span className="max-w-[140px] truncate font-mono text-[11px] font-medium text-foreground">
            {backgroundJob.targetLabel}
          </span>
          <ShimmerText className="hidden lg:inline max-w-[130px] truncate text-[10.5px]">
            {backgroundJob.phaseLabel}
          </ShimmerText>
        </button>
      )}
    </div>
  );
};
