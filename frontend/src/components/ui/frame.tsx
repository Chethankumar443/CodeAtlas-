import React from 'react';
import { cn } from '@/lib/utils';

/**
 * coss UI-inspired nested Frame primitive:
 * Outer muted bezel (`Frame`) wrapping crisp inner rounded cards (`FramePanel`).
 */
export const Frame: React.FC<React.HTMLAttributes<HTMLDivElement>> = ({
  className,
  ...props
}) => (
  <div
    data-slot="frame"
    className={cn(
      'relative flex flex-col gap-1 rounded-2xl border border-border/80 bg-muted/45 p-1',
      className,
    )}
    {...props}
  />
);

export const FramePanel: React.FC<React.HTMLAttributes<HTMLDivElement>> = ({
  className,
  ...props
}) => (
  <div
    data-slot="frame-panel"
    className={cn(
      'relative rounded-xl border border-border/80 bg-card p-4 shadow-xs',
      className,
    )}
    {...props}
  />
);

export const FrameHeader: React.FC<React.HTMLAttributes<HTMLDivElement>> = ({
  className,
  ...props
}) => (
  <div
    data-slot="frame-header"
    className={cn('flex flex-col gap-1 px-4 pt-3 pb-2', className)}
    {...props}
  />
);

export const FrameTitle: React.FC<React.HTMLAttributes<HTMLHeadingElement>> = ({
  className,
  ...props
}) => (
  <h3
    data-slot="frame-title"
    className={cn('text-[14px] font-semibold tracking-tight text-foreground', className)}
    {...props}
  />
);

export const FrameDescription: React.FC<React.HTMLAttributes<HTMLParagraphElement>> = ({
  className,
  ...props
}) => (
  <p
    data-slot="frame-description"
    className={cn('text-[12px] text-muted-foreground', className)}
    {...props}
  />
);

export const FrameFooter: React.FC<React.HTMLAttributes<HTMLDivElement>> = ({
  className,
  ...props
}) => (
  <div
    data-slot="frame-footer"
    className={cn('flex items-center justify-between gap-2 px-3 py-2.5', className)}
    {...props}
  />
);
