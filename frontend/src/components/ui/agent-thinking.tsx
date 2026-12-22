'use client';
import React, { useEffect, useState } from 'react';
import { ThinkingOrb, type OrbState } from 'thinking-orbs';
import { ChevronDownIcon, ChevronRightIcon, CheckCircleFillIcon } from '@primer/octicons-react';
import { cn } from '@/lib/utils';

interface ShimmerTextProps {
  children: React.ReactNode;
  className?: string;
}

/**
 * Sweeping gradient shimmer text inspired by elements.ai-sdk.dev/components/shimmer.
 */
export const ShimmerText: React.FC<ShimmerTextProps> = ({ children, className }) => (
  <span
    className={cn(
      'inline-block bg-clip-text text-transparent gris-shimmer-text',
      className,
    )}
  >
    {children}
  </span>
);

export interface ThinkingStep {
  label: string;
  status: 'complete' | 'active' | 'pending';
}

interface AgentThinkingProps {
  label: string;
  state?: OrbState;
  steps?: ThinkingStep[];
  startedAt?: number;
  className?: string;
  compact?: boolean;
}

/**
 * Agent UI thinking indicator combining thinking-orbs (dotted thought-orb canvas),
 * elements.ai-sdk.dev shimmer text, numbered step progress, animated counter, and elapsed timer.
 */
export const AgentThinking: React.FC<AgentThinkingProps> = ({
  label,
  state = 'working',
  steps,
  startedAt,
  className,
  compact = false,
}) => {
  const [elapsedMs, setElapsedMs] = useState(() =>
    startedAt ? Math.max(0, Date.now() - startedAt) : 0,
  );
  const [expanded, setExpanded] = useState(true);

  useEffect(() => {
    const anchor = startedAt ?? Date.now();
    setElapsedMs(Math.max(0, Date.now() - anchor));
    const id = setInterval(() => {
      setElapsedMs(Math.max(0, Date.now() - anchor));
    }, 100);
    return () => clearInterval(id);
  }, [startedAt]);

  const seconds = (elapsedMs / 1000).toFixed(1);

  // Compute live numbered step index and smooth progress percentage
  const totalSteps = steps?.length ?? 0;
  const activeStepIndex = steps
    ? Math.max(
        1,
        steps.findIndex((s) => s.status === 'active') + 1 ||
          steps.filter((s) => s.status === 'complete').length,
      )
    : 0;
  const completedCount = steps ? steps.filter((s) => s.status === 'complete').length : 0;
  const targetPct =
    totalSteps > 0
      ? Math.min(96, Math.round(((completedCount + 0.55) / totalSteps) * 100))
      : Math.min(95, Math.round((1 - Math.exp(-elapsedMs / 3500)) * 100));
  const animatedPct = Math.min(targetPct, Math.max(4, Math.round(elapsedMs / 45)));

  if (compact) {
    return (
      <div className={cn('inline-flex items-center gap-2.5 text-[12.5px]', className)}>
        <ThinkingOrb state={state} size={20} theme="auto" />
        <ShimmerText className="font-medium">{label}</ShimmerText>
        <span className="font-mono text-[11px] text-muted-foreground tabular-nums">
          {seconds}s
        </span>
      </div>
    );
  }

  return (
    <div
      className={cn(
        'rounded-lg border border-border bg-card/70 px-3.5 py-2.5 gris-rise',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <ThinkingOrb state={state} size={20} theme="auto" />
          <ShimmerText className="truncate text-[12.5px] font-medium">
            {label}
          </ShimmerText>
        </div>

        <div className="flex items-center gap-2.5 shrink-0 font-mono text-[11px] text-muted-foreground tabular-nums">
          {totalSteps > 0 && (
            <span className="text-foreground/80">
              {String(activeStepIndex).padStart(2, '0')}/{String(totalSteps).padStart(2, '0')}
            </span>
          )}
          <span>{animatedPct}%</span>
          <span className="text-muted-foreground/75">{seconds}s</span>
          {steps && steps.length > 0 && (
            <button
              type="button"
              onClick={() => setExpanded((prev) => !prev)}
              className="inline-flex h-5 w-5 items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground cursor-pointer"
              aria-label={expanded ? 'Collapse steps' : 'Expand steps'}
            >
              {expanded ? <ChevronDownIcon size={12} /> : <ChevronRightIcon size={12} />}
            </button>
          )}
        </div>
      </div>

      {steps && steps.length > 0 && expanded && (
        <div className="mt-2.5 ml-2.5 flex flex-col gap-1.5 border-l border-border pl-3.5">
          {steps.map((step, i) => (
            <div
              key={i}
              className="flex items-center gap-2 text-[11.5px] font-mono tabular-nums"
            >
              <span className="w-4 shrink-0 text-[10.5px] text-muted-foreground/60">
                {String(i + 1).padStart(2, '0')}
              </span>
              {step.status === 'complete' ? (
                <CheckCircleFillIcon size={12} className="shrink-0 text-emerald-500" />
              ) : step.status === 'active' ? (
                <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-foreground animate-pulse ml-0.5 mr-0.5" />
              ) : (
                <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-muted-foreground/30 ml-0.5 mr-0.5" />
              )}
              <span
                className={
                  step.status === 'active'
                    ? 'text-foreground'
                    : step.status === 'complete'
                      ? 'text-muted-foreground'
                      : 'text-muted-foreground/50'
                }
              >
                {step.label}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
