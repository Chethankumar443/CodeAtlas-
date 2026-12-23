'use client';
import React, { useState } from 'react';
import { motion } from 'framer-motion';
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

const SPRING_PILL = {
  type: 'spring' as const,
  stiffness: 440,
  damping: 34,
  mass: 0.75,
};

export const FloatingNav: React.FC<FloatingNavProps> = ({
  activeTab,
  setActiveTab,
  backgroundJob,
}) => {
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const isBgRunning = Boolean(backgroundJob?.running);

  const renderNavButton = (
    id: string,
    label: string,
    Icon: React.ComponentType<{ size?: number; className?: string }>,
    isSettings = false,
  ) => {
    const isActive = activeTab === id;
    const isHovered = hoveredId === id && !isActive;
    const showAnalyzeOrb = id === 'analyze' && isBgRunning && backgroundJob;
    const showInsightsReady =
      id === 'insights' && Boolean(backgroundJob?.hasUnreadResult) && !isActive;

    return (
      <motion.button
        key={id}
        type="button"
        data-tour={`nav-${id}`}
        onClick={() => setActiveTab(id)}
        onMouseEnter={() => setHoveredId(id)}
        onFocus={() => setHoveredId(id)}
        whileTap={{ scale: 0.96 }}
        aria-current={isActive ? 'page' : undefined}
        className={cn(
          'group relative flex h-8 items-center gap-1.5 rounded-full px-3.5 text-[12.5px] transition-colors duration-150 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring',
          isActive
            ? 'font-medium text-background'
            : 'font-normal text-muted-foreground hover:text-foreground',
        )}
      >
        {/* Sliding Hover Glass Highlight */}
        {isHovered && (
          <motion.span
            layoutId="codeatlas-nav-hover-pill"
            transition={SPRING_PILL}
            className="pointer-events-none absolute inset-0 rounded-full bg-foreground/[0.06] dark:bg-white/[0.08]"
          />
        )}

        {/* Sliding Active Pill */}
        {isActive && (
          <motion.span
            layoutId="codeatlas-nav-active-pill"
            transition={SPRING_PILL}
            className="pointer-events-none absolute inset-0 rounded-full bg-foreground shadow-[0_2px_10px_rgba(0,0,0,0.18)] dark:shadow-[0_2px_12px_rgba(0,0,0,0.45)]"
          />
        )}

        <span className="relative z-10 flex items-center gap-1.5">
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
                'shrink-0 transition-transform duration-200',
                isSettings ? 'group-hover:rotate-45' : 'group-hover:scale-110',
                isActive
                  ? 'text-background'
                  : 'text-muted-foreground/85 group-hover:text-foreground',
              )}
            />
          )}
          <span>{label}</span>

          {showAnalyzeOrb && (
            <span
              className={cn(
                'ml-0.5 inline-flex items-center rounded-full border px-1.5 py-0.5 font-mono text-[9.5px] leading-none tabular-nums',
                isActive
                  ? 'border-background/30 bg-background/15 text-background'
                  : 'border-border bg-secondary text-secondary-foreground',
              )}
            >
              {String(backgroundJob.phaseIndex + 1).padStart(2, '0')}/
              {String(backgroundJob.totalPhases).padStart(2, '0')}
            </span>
          )}

          {showInsightsReady && (
            <span
              className="ml-0.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500 animate-pulse"
              title="Analysis complete — click to view Insights"
            />
          )}
        </span>
      </motion.button>
    );
  };

  return (
    <div className="relative z-30 flex shrink-0 items-center justify-center gap-2.5 px-4 pt-3 pb-1.5 select-none">
      {/* Centered Floating Glassmorphism Navigation Pill */}
      <nav
        aria-label="Primary navigation"
        onMouseLeave={() => setHoveredId(null)}
        className={cn(
          'flex items-center gap-0.5 rounded-full p-1 transition-shadow duration-200',
          'border border-black/[0.08] bg-background/72 backdrop-blur-2xl backdrop-saturate-150',
          'shadow-[0_10px_30px_-8px_rgba(0,0,0,0.12),0_2px_6px_-1px_rgba(0,0,0,0.05)] ring-1 ring-white/70',
          'hover:shadow-[0_14px_34px_-8px_rgba(0,0,0,0.16),0_4px_10px_-2px_rgba(0,0,0,0.06)]',
          'dark:border-white/[0.12] dark:bg-zinc-900/70 dark:shadow-[0_12px_36px_-6px_rgba(0,0,0,0.6)] dark:ring-white/[0.07]',
        )}
      >
        {PRIMARY_ITEMS.map(({ id, label, icon }) => renderNavButton(id, label, icon))}

        <span className="mx-1 h-4 w-px bg-border/75" aria-hidden="true" />

        {renderNavButton('settings', 'Settings', GearIcon, true)}
      </nav>

      {/* Compact Floating Background Task Pill (only while scanning off the Analyze tab) */}
      {isBgRunning && backgroundJob && activeTab !== 'analyze' && (
        <motion.button
          type="button"
          whileHover={{ y: -1 }}
          whileTap={{ scale: 0.97 }}
          onClick={() => setActiveTab('analyze')}
          title={`Background scan: ${backgroundJob.targetLabel} — ${backgroundJob.phaseLabel}`}
          className={cn(
            'hidden md:flex h-9 items-center gap-2 rounded-full px-3 text-left transition-colors duration-150 cursor-pointer gris-rise',
            'border border-black/[0.08] bg-background/72 backdrop-blur-2xl shadow-sm',
            'dark:border-white/[0.12] dark:bg-zinc-900/70 hover:bg-accent/70',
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
        </motion.button>
      )}
    </div>
  );
};
