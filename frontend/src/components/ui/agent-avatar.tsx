'use client';
import React from 'react';
import { ThinkingOrb } from 'thinking-orbs';
import { cn } from '@/lib/utils';
import { GrisLogo } from './gris-logo';

export type AgentAvatarState = 'idle' | 'thinking' | 'streaming' | 'error';

interface AgentStudioAvatarProps {
  state?: AgentAvatarState;
  size?: 'sm' | 'md';
  className?: string;
}

/**
 * Agent Studio Avatar for Copilot — crisp geometric emblem with live
 * status halo and ThinkingOrb micro-motion when reasoning or streaming.
 */
export const AgentStudioAvatar: React.FC<AgentStudioAvatarProps> = ({
  state = 'idle',
  size = 'sm',
  className,
}) => {
  const dims = size === 'md' ? 'h-8 w-8 rounded-lg' : 'h-6 w-6 rounded-md';
  const dotColor =
    state === 'error'
      ? 'bg-destructive'
      : state === 'streaming'
        ? 'bg-emerald-500 animate-pulse'
        : state === 'thinking'
          ? 'bg-blue-500 animate-pulse'
          : 'bg-emerald-500/80';

  return (
    <div
      className={cn(
        'relative inline-flex shrink-0 items-center justify-center border border-border bg-card shadow-2xs select-none',
        dims,
        state === 'thinking' || state === 'streaming'
          ? 'ring-2 ring-foreground/15 transition-shadow duration-300'
          : '',
        className,
      )}
      aria-hidden="true"
    >
      {state === 'thinking' || state === 'streaming' ? (
        <span className="flex items-center justify-center overflow-hidden">
          <span className={size === 'md' ? 'scale-90' : 'scale-75'}>
            <ThinkingOrb
              state={state === 'streaming' ? 'composing' : 'solving'}
              size={20}
              theme="auto"
            />
          </span>
        </span>
      ) : (
        <GrisLogo size={size === 'md' ? 18 : 14} />
      )}
      <span
        className={cn(
          'absolute -bottom-0.5 -right-0.5 h-2 w-2 rounded-full border border-background',
          dotColor,
        )}
      />
    </div>
  );
};
