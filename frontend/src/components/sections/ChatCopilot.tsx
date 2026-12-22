'use client';
import React, { useState, useRef, useEffect, useCallback } from 'react';
import {
  ArrowUpIcon,
  SyncIcon,
  ArrowUpRightIcon,
  RepoIcon,
  ChevronDownIcon,
  CheckIcon,
  FileDirectoryIcon,
  SquareIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import {
  Popover,
  PopoverTrigger,
  PopoverPopup,
} from '@/components/ui/popover';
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
import { AgentStudioAvatar, type AgentAvatarState } from '@/components/ui/agent-avatar';
import { ApiService } from '../../lib/api';
import type { ChatMessage, SessionHistoryItem } from '../../types';

interface ChatCopilotProps {
  initialPromptText?: string;
  sessionId?: number;
  activeRepoName?: string;
  onSelectSession?: (sessionId: number, repoName: string) => void;
  onDropOrPickFolder?: (folderPath: string) => void;
}

const STARTERS = [
  'Summarize the core architecture and entry points.',
  'Identify security boundaries, secret risks, and external dependencies.',
  'Outline a clean incremental plan to port this codebase to Rust.',
];

function toComposerValue(text: string): ComposerValue {
  return text ? [{ type: 'text', text }] : [];
}

function extractErrorMessage(err: unknown): string {
  if (typeof err === 'string' && err.trim()) return err;
  if (err && typeof err === 'object' && 'message' in err && typeof (err as any).message === 'string') {
    return (err as any).message;
  }
  return 'Check your provider settings, model selection, and API key in Settings.';
}

export const ChatCopilot: React.FC<ChatCopilotProps> = ({
  initialPromptText = '',
  sessionId,
  activeRepoName,
  onSelectSession,
  onDropOrPickFolder,
}) => {
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [composerValue, setComposerValue] = useState<ComposerValue>([]);
  const [loading, setLoading] = useState(false);
  const [streamingText, setStreamingText] = useState('');
  const [thinkingStage, setThinkingStage] = useState(0);
  const [lastError, setLastError] = useState(false);
  const [repoList, setRepoList] = useState<SessionHistoryItem[]>([]);
  const [repoPickerOpen, setRepoPickerOpen] = useState(false);
  const [selectedSessionId, setSelectedSessionId] = useState<number | undefined>(sessionId);
  const [selectedRepoLabel, setSelectedRepoLabel] = useState<string>(activeRepoName || '');
  const bottomRef = useRef<HTMLDivElement>(null);
  const streamingRef = useRef('');

  useEffect(() => {
    if (sessionId !== undefined) setSelectedSessionId(sessionId);
  }, [sessionId]);

  useEffect(() => {
    if (activeRepoName) setSelectedRepoLabel(activeRepoName);
  }, [activeRepoName]);

  const loadRepoHistory = useCallback(() => {
    ApiService.getHistory()
      .then((items) => {
        setRepoList(items || []);
        if (!selectedSessionId && items && items.length > 0) {
          const first = items[0];
          const sid = Number(first.sessionId ?? first.id);
          if (sid) {
            setSelectedSessionId(sid);
            setSelectedRepoLabel(first.repoName || first.repoUrl);
          }
        }
      })
      .catch(() => {});
  }, [selectedSessionId]);

  useEffect(() => {
    loadRepoHistory();
  }, [loadRepoHistory]);

  useEffect(() => {
    if (initialPromptText) {
      setComposerValue(
        toComposerValue(`Explain how to implement this blueprint:\n\n${initialPromptText.slice(0, 600)}…`),
      );
    }
  }, [initialPromptText]);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages, loading, streamingText]);

  useEffect(() => {
    if (!loading) {
      setThinkingStage(0);
      return;
    }
    const t = setTimeout(() => setThinkingStage(1), 900);
    return () => clearTimeout(t);
  }, [loading]);

  // Listen for live streamed tokens from Rust cmd_chat_stream
  useEffect(() => {
    const onChunk = (e: Event) => {
      const delta = (e as CustomEvent<string>).detail;
      if (typeof delta === 'string' && delta.length > 0) {
        streamingRef.current += delta;
        setStreamingText(streamingRef.current);
      }
    };
    window.addEventListener('gris:chat-chunk', onChunk);
    return () => window.removeEventListener('gris:chat-chunk', onChunk);
  }, []);

  const handleStop = async () => {
    await ApiService.stopChatStream().catch(() => {});
  };

  const handlePickFolderFromCopilot = async () => {
    setRepoPickerOpen(false);
    try {
      const folder = await ApiService.pickLocalFolder();
      if (folder && onDropOrPickFolder) {
        onDropOrPickFolder(folder);
      }
    } catch {}
  };

  const sendMessage = async (text?: string) => {
    const content = (text ?? getComposerText(composerValue)).trim();
    if (!content || loading) return;

    const priorHistory = [...messages];
    const userMsg: ChatMessage = {
      id: `u-${Date.now()}`,
      role: 'user',
      content,
      timestamp: new Date().toISOString(),
    };
    setMessages([...priorHistory, userMsg]);
    if (!text) setComposerValue([]);
    setLoading(true);
    setLastError(false);
    streamingRef.current = '';
    setStreamingText('');

    try {
      const fullReply = await ApiService.streamChatMessage(
        content,
        priorHistory,
        selectedSessionId ? String(selectedSessionId) : undefined,
      );
      const finalContent = (fullReply || streamingRef.current || 'No response received.').trim();
      setMessages((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: 'assistant',
          content: finalContent,
          timestamp: new Date().toISOString(),
        },
      ]);
    } catch (err: unknown) {
      setLastError(true);
      const partial = streamingRef.current.trim();
      const errMsg = extractErrorMessage(err);
      setMessages((prev) => [
        ...prev,
        {
          id: `e-${Date.now()}`,
          role: 'assistant',
          content: partial ? `${partial}\n\n[Stopped: ${errMsg}]` : `Request failed: ${errMsg}`,
          timestamp: new Date().toISOString(),
        },
      ]);
    } finally {
      streamingRef.current = '';
      setStreamingText('');
      setLoading(false);
    }
  };

  const avatarState: AgentAvatarState = loading
    ? streamingText
      ? 'streaming'
      : 'thinking'
    : lastError
      ? 'error'
      : 'idle';

  const copilotSteps: ThinkingStep[] = [
    {
      label: selectedSessionId
        ? `Loading blueprint context (${selectedRepoLabel || `session #${selectedSessionId}`})`
        : 'Preparing repository context',
      status: thinkingStage > 0 ? 'complete' : 'active',
    },
    {
      label: 'Streaming technical response',
      status: thinkingStage > 0 ? 'active' : 'pending',
    },
  ];

  return (
    <div className="flex flex-1 flex-col overflow-hidden bg-background">
      {/* Minimal Header with Agent Studio Avatar */}
      <div className="flex items-center justify-between border-b border-border px-6 py-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <AgentStudioAvatar state={avatarState} size="sm" />
          <div className="flex items-baseline gap-2 min-w-0">
            <h2 className="text-[14px] font-semibold tracking-tight text-foreground">Copilot</h2>
            {selectedRepoLabel ? (
              <span className="truncate font-mono text-[11px] text-muted-foreground">
                {selectedRepoLabel}
              </span>
            ) : selectedSessionId ? (
              <span className="font-mono text-[11px] text-muted-foreground tabular-nums">
                session #{selectedSessionId}
              </span>
            ) : null}
          </div>
        </div>
        {messages.length > 0 && (
          <Button variant="ghost" size="xs" onClick={() => setMessages([])} disabled={loading}>
            <SyncIcon size={12} />
            <span>Clear</span>
          </Button>
        )}
      </div>

      {/* Editorial Transcript */}
      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto flex max-w-[740px] flex-col">
          {messages.length === 0 ? (
            <div className="py-8 gris-rise">
              <div className="flex items-center gap-3">
                <AgentStudioAvatar state={avatarState} size="md" />
                <div>
                  <h3 className="text-[15px] font-medium text-foreground">
                    Ask GRIS Agent Studio
                  </h3>
                  <p className="mt-0.5 text-[12.5px] text-muted-foreground">
                    Select any indexed repository below (or drop a local folder) to ground answers in its redacted blueprint.
                  </p>
                </div>
              </div>

              <div className="mt-5 divide-y divide-border rounded-lg border border-border bg-card/50">
                {STARTERS.map((prompt) => (
                  <button
                    key={prompt}
                    type="button"
                    onClick={() => sendMessage(prompt)}
                    className="group flex w-full items-center justify-between gap-4 px-3.5 py-2.5 text-left text-[12.5px] text-muted-foreground transition-colors hover:bg-accent/50 hover:text-foreground cursor-pointer"
                  >
                    <span>{prompt}</span>
                    <ArrowUpRightIcon
                      size={13}
                      className="shrink-0 opacity-35 transition-opacity group-hover:opacity-100"
                    />
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <div className="flex flex-col">
              {messages.map((msg, idx) => {
                const isUser = msg.role === 'user';
                return (
                  <React.Fragment key={msg.id}>
                    <div className="py-4 gris-rise">
                      <div className="mb-1.5 flex items-center gap-2 font-mono text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
                        {!isUser && <AgentStudioAvatar state="idle" size="sm" />}
                        <span>{isUser ? 'You' : 'GRIS Agent'}</span>
                      </div>
                      <div
                        className={`text-[13px] leading-[1.65] whitespace-pre-wrap ${
                          isUser ? 'text-foreground font-medium' : 'text-foreground/90 pl-8'
                        }`}
                      >
                        {msg.content}
                      </div>
                    </div>
                    {idx < messages.length - 1 && <Separator />}
                  </React.Fragment>
                );
              })}

              {loading && (
                <>
                  <Separator />
                  <div className="py-4">
                    {streamingText ? (
                      <div className="gris-rise">
                        <div className="mb-1.5 flex items-center gap-2 font-mono text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
                          <AgentStudioAvatar state="streaming" size="sm" />
                          <span>GRIS Agent · streaming</span>
                        </div>
                        <div className="pl-8 text-[13px] leading-[1.65] whitespace-pre-wrap text-foreground/90">
                          {streamingText}
                          <span className="ml-0.5 inline-block h-3.5 w-1.5 animate-pulse bg-foreground/70 align-middle" />
                        </div>
                      </div>
                    ) : (
                      <AgentThinking
                        label={
                          thinkingStage === 0
                            ? 'Reading repository blueprint…'
                            : 'Reasoning over codebase architecture…'
                        }
                        state={thinkingStage === 0 ? 'searching' : 'composing'}
                        steps={copilotSteps}
                      />
                    )}
                  </div>
                </>
              )}
            </div>
          )}
          <div ref={bottomRef} />
        </div>
      </div>

      {/* Official coss UI Composer with History Repository Picker + Stop Button */}
      <div className="px-6 pb-5 pt-2">
        <div className="mx-auto max-w-[740px]">
          <Composer
            value={composerValue}
            onValueChange={setComposerValue}
            onSubmit={(val) => {
              const text = getComposerText(val).trim();
              if (text) sendMessage(text);
            }}
            submitDisabled={loading}
            submitOnEnter="desktop"
          >
            <ComposerInput
              aria-label="Ask about this repository"
              placeholder={
                selectedRepoLabel
                  ? `Ask about ${selectedRepoLabel} architecture, modules, or trade-offs…`
                  : 'Select a repository below or ask about architecture, modules, or trade-offs…'
              }
              render={<textarea rows={2} />}
            />
            <ComposerActions>
              <ComposerActionGroup>
                <Popover
                  open={repoPickerOpen}
                  onOpenChange={(open) => {
                    setRepoPickerOpen(open);
                    if (open) loadRepoHistory();
                  }}
                >
                  <PopoverTrigger
                    className="inline-flex h-7 items-center gap-1.5 rounded-md border border-border bg-background/80 px-2 font-mono text-[11px] text-foreground transition-colors hover:bg-accent cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    aria-label="Select repository context from history"
                  >
                    <RepoIcon size={12} className="shrink-0 text-muted-foreground" />
                    <span className="max-w-[180px] truncate">
                      {selectedRepoLabel || (selectedSessionId ? `Session #${selectedSessionId}` : 'Select repository')}
                    </span>
                    <ChevronDownIcon size={11} className="shrink-0 text-muted-foreground" />
                  </PopoverTrigger>

                  <PopoverPopup side="top" align="start" sideOffset={8} className="w-[300px] p-2">
                    <div className="px-2 py-1 text-[11px] font-medium text-muted-foreground">
                      Indexed repositories ({repoList.length})
                    </div>
                    <Separator className="my-1.5" />
                    <div className="max-h-[210px] overflow-y-auto flex flex-col gap-0.5">
                      {repoList.length === 0 ? (
                        <div className="px-2 py-4 text-center text-[12px] text-muted-foreground">
                          No repositories indexed yet. Analyze a repo or pick a local folder.
                        </div>
                      ) : (
                        repoList.map((item) => {
                          const sid = Number(item.sessionId ?? item.id);
                          const isSelected = sid === selectedSessionId;
                          return (
                            <button
                              key={item.id}
                              type="button"
                              onClick={() => {
                                setSelectedSessionId(sid);
                                setSelectedRepoLabel(item.repoName || item.repoUrl);
                                onSelectSession?.(sid, item.repoName || item.repoUrl);
                                setRepoPickerOpen(false);
                              }}
                              className="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-accent cursor-pointer"
                            >
                              <div className="min-w-0 flex-1">
                                <div className="truncate font-mono text-[11.5px] font-medium text-foreground">
                                  {item.repoName}
                                </div>
                                <div className="font-mono text-[10px] text-muted-foreground tabular-nums">
                                  {item.language || 'Unknown'} · {item.fileCount ?? 0} files
                                </div>
                              </div>
                              {isSelected && <CheckIcon size={13} className="shrink-0 text-emerald-500" />}
                            </button>
                          );
                        })
                      )}
                    </div>
                    <Separator className="my-1.5" />
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      className="w-full justify-start"
                      onClick={handlePickFolderFromCopilot}
                    >
                      <FileDirectoryIcon size={12} />
                      <span>Analyze local folder…</span>
                    </Button>
                  </PopoverPopup>
                </Popover>
              </ComposerActionGroup>

              <ComposerActionGroup align="end">
                {loading ? (
                  <Button
                    type="button"
                    size="xs"
                    variant="destructive"
                    onClick={handleStop}
                    aria-label="Stop generating"
                  >
                    <SquareIcon size={11} />
                    <span>Stop</span>
                  </Button>
                ) : (
                  <ComposerSubmit
                    render={
                      <Button
                        size="icon-sm"
                        aria-label="Send message"
                        disabled={loading}
                      >
                        <ArrowUpIcon size={14} />
                      </Button>
                    }
                  />
                )}
              </ComposerActionGroup>
            </ComposerActions>
          </Composer>
        </div>
      </div>
    </div>
  );
};
