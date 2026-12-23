'use client';
import React, { useState, useRef, useEffect, useCallback, useMemo } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  ArrowUpIcon,
  ArrowUpRightIcon,
  RepoIcon,
  ChevronDownIcon,
  CheckIcon,
  FileDirectoryIcon,
  SquareIcon,
  CodeIcon,
  CopyIcon,
  HistoryIcon,
  PlusIcon,
  TrashIcon,
  CommentDiscussionIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { Separator } from '@/components/ui/separator';
import {
  Popover,
  PopoverTrigger,
  PopoverPopup,
} from '@/components/ui/popover';
import {
  Sheet,
  SheetPopup,
  SheetHeader,
  SheetTitle,
  SheetDescription,
} from '@/components/ui/sheet';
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
import { MarkdownMessage } from '@/components/ai-elements/markdown-message';
import { CodeBlock } from '@/components/ai-elements/code-block';
import { ApiService, type ChatRouteMeta, type ChatThreadRecord, type FileSlice } from '../../lib/api';
import { predictQueryRoute } from '../../lib/copilot-utils';
import type { ChatMessage, SessionHistoryItem } from '../../types';

interface ChatCopilotProps {
  initialPromptText?: string;
  sessionId?: number;
  activeRepoName?: string;
  onSelectSession?: (sessionId: number, repoName: string) => void;
  onDropOrPickFolder?: (folderPath: string) => void;
}

interface RichChatMessage extends ChatMessage {
  routeMeta?: ChatRouteMeta;
}

const STARTERS = [
  'List symbols in this repository (Tier 0 · 0 tokens)',
  'Summarize the core architecture and entry points.',
  'Identify security boundaries, secret risks, and external dependencies.',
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

function makeThreadTitle(text: string): string {
  const cleaned = text.replace(/\s+/g, ' ').trim();
  if (!cleaned) return 'New chat';
  return cleaned.length > 56 ? `${cleaned.slice(0, 56).trim()}…` : cleaned;
}

export const ChatCopilot: React.FC<ChatCopilotProps> = ({
  initialPromptText = '',
  sessionId,
  activeRepoName,
  onSelectSession,
  onDropOrPickFolder,
}) => {
  const [messages, setMessages] = useState<RichChatMessage[]>([]);
  const [composerValue, setComposerValue] = useState<ComposerValue>([]);
  const [loading, setLoading] = useState(false);
  const [streamingText, setStreamingText] = useState('');
  const [activeRouteMeta, setActiveRouteMeta] = useState<ChatRouteMeta | null>(null);
  const [thinkingStage, setThinkingStage] = useState(0);
  const [lastError, setLastError] = useState(false);
  const [repoList, setRepoList] = useState<SessionHistoryItem[]>([]);
  const [repoPickerOpen, setRepoPickerOpen] = useState(false);
  const [selectedSessionId, setSelectedSessionId] = useState<number | undefined>(sessionId);
  const [selectedRepoLabel, setSelectedRepoLabel] = useState<string>(activeRepoName || '');

  // Persisted Copilot chat history (ChatGPT-style recent threads)
  const [threads, setThreads] = useState<ChatThreadRecord[]>([]);
  const [activeThreadId, setActiveThreadId] = useState<number | null>(null);
  const [threadsOpen, setThreadsOpen] = useState(false);
  const [threadsLoading, setThreadsLoading] = useState(false);

  // Milestone 2: Citation code-preview Sheet state
  const [citationOpen, setCitationOpen] = useState(false);
  const [citationLoading, setCitationLoading] = useState(false);
  const [citationError, setCitationError] = useState<string | null>(null);
  const [citationSlice, setCitationSlice] = useState<FileSlice | null>(null);
  const [citationTarget, setCitationTarget] = useState<{ filePath: string; line: number } | null>(null);
  const [copiedSlice, setCopiedSlice] = useState(false);
  const [copiedMsgId, setCopiedMsgId] = useState<string | null>(null);

  const bottomRef = useRef<HTMLDivElement>(null);
  const streamingRef = useRef('');
  const routeMetaRef = useRef<ChatRouteMeta | null>(null);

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

  const refreshThreads = useCallback(async () => {
    setThreadsLoading(true);
    try {
      const items = await ApiService.listChatThreads();
      setThreads(items || []);
    } catch {
      // ignore in non-Tauri browser preview
    } finally {
      setThreadsLoading(false);
    }
  }, []);

  useEffect(() => {
    loadRepoHistory();
  }, [loadRepoHistory]);

  useEffect(() => {
    refreshThreads();
  }, [refreshThreads]);

  const handleNewChat = () => {
    if (loading) return;
    setActiveThreadId(null);
    setMessages([]);
    setLastError(false);
    setStreamingText('');
    setActiveRouteMeta(null);
    setThreadsOpen(false);
  };

  const handleSelectThread = async (thread: ChatThreadRecord) => {
    if (loading) return;
    setActiveThreadId(thread.id);
    setLastError(false);
    setStreamingText('');
    setActiveRouteMeta(null);
    if (thread.session_id) {
      setSelectedSessionId(thread.session_id);
      if (thread.repo_name) {
        setSelectedRepoLabel(thread.repo_name);
        onSelectSession?.(thread.session_id, thread.repo_name);
      }
    }
    try {
      const stored = await ApiService.getChatMessages(thread.id);
      const hydrated: RichChatMessage[] = stored.map((m) => {
        let routeMeta: ChatRouteMeta | undefined;
        if (m.route_meta_json) {
          try {
            routeMeta = JSON.parse(m.route_meta_json) as ChatRouteMeta;
          } catch {}
        }
        return {
          id: `db-${m.id}`,
          role: m.role === 'user' ? 'user' : 'assistant',
          content: m.content,
          timestamp: m.created_at,
          routeMeta,
        };
      });
      setMessages(hydrated);
    } catch {
      setMessages([]);
    }
    setThreadsOpen(false);
  };

  const handleDeleteThread = async (threadId: number, e: React.MouseEvent) => {
    e.stopPropagation();
    try {
      await ApiService.deleteChatThread(threadId);
      setThreads((prev) => prev.filter((t) => t.id !== threadId));
      if (activeThreadId === threadId) {
        setActiveThreadId(null);
        setMessages([]);
        setLastError(false);
      }
    } catch {}
  };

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

  // Listen for live streamed tokens & route metadata from Rust cmd_chat_stream
  useEffect(() => {
    const onChunk = (e: Event) => {
      const delta = (e as CustomEvent<string>).detail;
      if (typeof delta === 'string' && delta.length > 0) {
        streamingRef.current += delta;
        setStreamingText(streamingRef.current);
      }
    };
    const onMeta = (e: Event) => {
      const meta = (e as CustomEvent<ChatRouteMeta>).detail;
      if (meta && typeof meta.tier === 'number') {
        routeMetaRef.current = meta;
        setActiveRouteMeta(meta);
      }
    };
    window.addEventListener('codeatlas:chat-chunk', onChunk);
    window.addEventListener('codeatlas:chat-meta', onMeta);
    return () => {
      window.removeEventListener('codeatlas:chat-chunk', onChunk);
      window.removeEventListener('codeatlas:chat-meta', onMeta);
    };
  }, []);

  // Esc cancels active streaming
  useEffect(() => {
    if (!loading) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        ApiService.stopChatStream().catch(() => {});
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [loading]);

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

  const openCitationPreview = async (filePath: string, line: number) => {
    setCitationTarget({ filePath, line });
    setCitationOpen(true);
    setCitationError(null);
    setCitationSlice(null);
    setCopiedSlice(false);
    if (!selectedSessionId) {
      setCitationError('Select an indexed repository first to preview local code slices.');
      return;
    }
    setCitationLoading(true);
    try {
      const slice = await ApiService.getFileSlice(selectedSessionId, filePath, line, 20);
      setCitationSlice(slice);
    } catch (err: unknown) {
      setCitationError(extractErrorMessage(err));
    } finally {
      setCitationLoading(false);
    }
  };

  const handleCopySlice = async () => {
    if (!citationSlice) return;
    const raw = citationSlice.lines.map((l) => `${l.line_number}: ${l.text}`).join('\n');
    try {
      await navigator.clipboard.writeText(raw);
      setCopiedSlice(true);
      setTimeout(() => setCopiedSlice(false), 1800);
    } catch {}
  };

  const sendMessage = async (text?: string) => {
    const content = (text ?? getComposerText(composerValue)).trim();
    if (!content || loading) return;

    const priorHistory = [...messages];
    const userMsg: RichChatMessage = {
      id: `u-${Date.now()}`,
      role: 'user',
      content,
      timestamp: new Date().toISOString(),
    };
    setMessages([...priorHistory, userMsg]);
    setComposerValue([]);
    setLoading(true);
    setLastError(false);
    streamingRef.current = '';
    routeMetaRef.current = null;
    setStreamingText('');
    setActiveRouteMeta(null);

    let threadId = activeThreadId;
    try {
      if (!threadId) {
        const created = await ApiService.createChatThread(
          selectedSessionId ?? null,
          selectedRepoLabel || '',
          makeThreadTitle(content),
        );
        threadId = created.id;
        setActiveThreadId(created.id);
      }
      await ApiService.appendChatMessage(threadId, 'user', content);
      refreshThreads();
    } catch {
      // Non-fatal in browser preview
    }

    try {
      const fullReply = await ApiService.streamChatMessage(
        content,
        priorHistory,
        selectedSessionId ? String(selectedSessionId) : undefined,
      );
      const finalContent = (fullReply || streamingRef.current || 'No response received.').trim();
      const meta = routeMetaRef.current ?? undefined;
      setMessages((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: 'assistant',
          content: finalContent,
          timestamp: new Date().toISOString(),
          routeMeta: meta,
        },
      ]);
      if (threadId) {
        ApiService.appendChatMessage(threadId, 'assistant', finalContent, meta)
          .then(() => refreshThreads())
          .catch(() => {});
      }
    } catch (err: unknown) {
      setLastError(true);
      const partial = streamingRef.current.trim();
      const errMsg = extractErrorMessage(err);
      const errorContent = partial ? `${partial}\n\n[Stopped: ${errMsg}]` : `Request failed: ${errMsg}`;
      setMessages((prev) => [
        ...prev,
        {
          id: `e-${Date.now()}`,
          role: 'assistant',
          content: errorContent,
          timestamp: new Date().toISOString(),
        },
      ]);
      if (threadId) {
        ApiService.appendChatMessage(threadId, 'assistant', errorContent)
          .then(() => refreshThreads())
          .catch(() => {});
      }
    } finally {
      streamingRef.current = '';
      setStreamingText('');
      setLoading(false);
    }
  };

  const handleCopyMessage = async (msgId: string, content: string) => {
    try {
      await navigator.clipboard.writeText(content);
      setCopiedMsgId(msgId);
      setTimeout(() => setCopiedMsgId(null), 1800);
    } catch {}
  };

  const draftText = getComposerText(composerValue);
  const preSendEstimate = useMemo(() => predictQueryRoute(draftText), [draftText]);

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
        ? `Routing query over local graph (${selectedRepoLabel || `session #${selectedSessionId}`})`
        : 'Preparing repository context',
      status: thinkingStage > 0 ? 'complete' : 'active',
    },
    {
      label: 'Streaming grounded response',
      status: thinkingStage > 0 ? 'active' : 'pending',
    },
  ];

  return (
    <div className="flex flex-1 flex-col overflow-hidden bg-background">
      {/* Editorial Transcript */}
      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto flex max-w-[780px] flex-col">
          {messages.length === 0 ? (
            <div className="py-8 gris-rise">
              <div className="flex items-center gap-3">
                <AgentStudioAvatar state={avatarState} size="md" />
                <div>
                  <h3 className="text-[15px] font-medium text-foreground">
                    Ask CodeAtlas Copilot
                  </h3>
                  <p className="mt-0.5 text-[12.5px] text-muted-foreground">
                    Structural queries run locally at 0 tokens; deeper questions pull surgical code slices with clickable file:line citations.
                  </p>
                </div>
              </div>

              <div className="mt-5 divide-y divide-border rounded-lg border border-border bg-card/50">
                {STARTERS.map((prompt) => (
                  <button
                    key={prompt}
                    type="button"
                    onClick={() => sendMessage(prompt.replace(' (Tier 0 · 0 tokens)', ''))}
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
            <div className="flex flex-col gap-5 py-2">
              {messages.map((msg) => {
                const isUser = msg.role === 'user';
                return (
                  <motion.div
                    key={msg.id}
                    initial={{ opacity: 0, x: isUser ? 16 : -10, y: isUser ? 8 : 6 }}
                    animate={{ opacity: 1, x: 0, y: 0 }}
                    transition={{ type: 'spring', stiffness: 420, damping: 32, mass: 0.7 }}
                    className={`flex flex-col ${isUser ? 'items-end' : 'items-start'}`}
                  >
                    {isUser ? (
                      <div className="max-w-[78%] rounded-2xl rounded-br-sm border border-border bg-muted/75 px-4 py-2.5 text-[13px] font-medium leading-[1.6] whitespace-pre-wrap text-foreground shadow-sm">
                        {msg.content}
                      </div>
                    ) : (
                      <div className="w-full max-w-[94%]">
                        <div className="mb-2 flex items-center justify-between gap-2">
                          <div className="flex items-center gap-2 font-mono text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
                            <AgentStudioAvatar state="idle" size="sm" />
                            <span>CodeAtlas Agent</span>
                            {msg.routeMeta && (
                              <Badge
                                variant={msg.routeMeta.tier === 0 ? 'success' : 'secondary'}
                                className="font-mono text-[10px] normal-case tracking-normal px-1.5 py-0"
                              >
                                {msg.routeMeta.tier_label}
                              </Badge>
                            )}
                          </div>
                          <button
                            type="button"
                            onClick={() => handleCopyMessage(msg.id, msg.content)}
                            className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[10.5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
                            title="Copy message"
                          >
                            {copiedMsgId === msg.id ? (
                              <>
                                <CheckIcon size={11} className="text-emerald-500" />
                                <span className="text-emerald-600 dark:text-emerald-400">Copied</span>
                              </>
                            ) : (
                              <>
                                <CopyIcon size={11} />
                                <span>Copy</span>
                              </>
                            )}
                          </button>
                        </div>
                        <div className="pl-8">
                          <MarkdownMessage
                            content={msg.content}
                            onOpenCitation={openCitationPreview}
                          />
                        </div>
                      </div>
                    )}
                  </motion.div>
                );
              })}

              <AnimatePresence mode="wait">
                {loading && (
                  <motion.div
                    key={streamingText ? 'streaming-reply' : 'thinking-state'}
                    initial={{ opacity: 0, x: -10, y: 6 }}
                    animate={{ opacity: 1, x: 0, y: 0 }}
                    exit={{ opacity: 0, y: -4 }}
                    transition={{ type: 'spring', stiffness: 400, damping: 32, mass: 0.7 }}
                    className="w-full max-w-[94%] pt-1"
                  >
                    {streamingText ? (
                      <div>
                        <div className="mb-2 flex items-center gap-2 font-mono text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
                          <AgentStudioAvatar state="streaming" size="sm" />
                          <span>CodeAtlas Agent · streaming</span>
                          {activeRouteMeta && (
                            <Badge variant="secondary" className="font-mono text-[10px] normal-case tracking-normal px-1.5 py-0">
                              {activeRouteMeta.tier_label}
                            </Badge>
                          )}
                        </div>
                        <div className="pl-8">
                          <MarkdownMessage
                            content={streamingText}
                            onOpenCitation={openCitationPreview}
                          />
                          <span className="mt-1 inline-block h-3.5 w-1.5 animate-pulse bg-foreground/70 align-middle" />
                        </div>
                      </div>
                    ) : (
                      <AgentThinking
                        label={
                          thinkingStage === 0
                            ? 'Querying local SQLite Code Graph…'
                            : 'Reasoning over matched code slices…'
                        }
                        state={thinkingStage === 0 ? 'searching' : 'composing'}
                        steps={copilotSteps}
                      />
                    )}
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          )}
          <div ref={bottomRef} />
        </div>
      </div>

      {/* Official coss UI Composer with History Repo Picker + Pre-Send Token Meter + Stop Button */}
      <div className="px-6 pb-5 pt-2">
        <div className="mx-auto max-w-[780px]">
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
                  ? `Ask about ${selectedRepoLabel} (try "list symbols" or "who imports config.rs")…`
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
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={() => {
                    setThreadsOpen(true);
                    refreshThreads();
                  }}
                  title="Open recent Copilot chats"
                  aria-label="Recent chats"
                >
                  <HistoryIcon size={12} />
                  <span>Chats{threads.length > 0 ? ` (${threads.length})` : ''}</span>
                </Button>
                {messages.length > 0 && (
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    onClick={handleNewChat}
                    disabled={loading}
                    title="Start a new chat"
                  >
                    <PlusIcon size={12} />
                    <span>New chat</span>
                  </Button>
                )}
              </ComposerActionGroup>

              <ComposerActionGroup align="end">
                <Badge
                  variant={preSendEstimate.tier === 0 ? 'success' : 'outline'}
                  className="hidden sm:inline-flex font-mono text-[10px] tabular-nums"
                  title="Predicted 3-Tier Query Router path and token cost before sending"
                >
                  {preSendEstimate.label}
                </Badge>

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

      {/* Milestone 2: Clickable file:line Code Preview Sheet */}
      <Sheet open={citationOpen} onOpenChange={setCitationOpen}>
        <SheetPopup side="right" className="max-w-xl p-0">
          <SheetHeader className="border-b border-border px-5 py-4 pr-12">
            <SheetTitle className="font-mono text-[13px] truncate">
              {citationTarget ? `${citationTarget.filePath}:${citationTarget.line}` : 'Code slice'}
            </SheetTitle>
            <SheetDescription className="text-[12px]">
              {citationSlice
                ? `Lines ${citationSlice.start_line}–${citationSlice.end_line} of ${citationSlice.total_lines} (redacted local graph cache)`
                : 'Local SQLite Code Graph preview'}
            </SheetDescription>
          </SheetHeader>

          <div className="flex items-center justify-between border-b border-border bg-muted/30 px-5 py-2">
            <span className="font-mono text-[11px] text-muted-foreground">
              {selectedRepoLabel || `Session #${selectedSessionId ?? '—'}`}
            </span>
            <Button
              size="xs"
              variant="outline"
              disabled={!citationSlice}
              onClick={handleCopySlice}
            >
              {copiedSlice ? <CheckIcon size={12} /> : <CopyIcon size={12} />}
              <span>{copiedSlice ? 'Copied' : 'Copy slice'}</span>
            </Button>
          </div>

          <div className="flex-1 overflow-auto p-4 font-mono text-[11.5px] leading-relaxed">
            {citationLoading ? (
              <div className="py-10 text-center text-muted-foreground">Loading local code slice…</div>
            ) : citationError ? (
              <div className="rounded-md border border-destructive/30 bg-destructive/10 p-3 text-[12px] text-destructive">
                {citationError}
              </div>
            ) : citationSlice ? (
              <CodeBlock
                code={citationSlice.lines.map((ln) => ln.text).join('\n')}
                language={citationSlice.file_path.split('.').pop() || 'text'}
                startLine={citationSlice.start_line}
                highlightLine={citationSlice.highlight_line}
                maxHeightClass="max-h-[calc(100vh-190px)]"
              />
            ) : null}
          </div>
        </SheetPopup>
      </Sheet>
      {/* Persisted Copilot Chat History Slide-Out Sheet */}
      <Sheet open={threadsOpen} onOpenChange={setThreadsOpen}>
        <SheetPopup side="left" className="max-w-sm p-0 flex flex-col">
          <SheetHeader className="border-b border-border px-5 py-4 pr-12">
            <SheetTitle className="flex items-center gap-2 text-[14px]">
              <CommentDiscussionIcon size={15} />
              <span>Recent chats</span>
            </SheetTitle>
            <SheetDescription className="text-[12px]">
              Local SQLite conversations sorted by latest activity.
            </SheetDescription>
          </SheetHeader>

          <div className="border-b border-border px-4 py-2.5">
            <Button
              type="button"
              size="xs"
              variant="outline"
              className="w-full justify-center"
              onClick={handleNewChat}
              disabled={loading}
            >
              <PlusIcon size={12} />
              <span>New chat</span>
            </Button>
          </div>

          <div className="flex-1 overflow-y-auto p-2 flex flex-col gap-1">
            {threadsLoading && threads.length === 0 ? (
              <div className="px-3 py-8 text-center text-[12px] text-muted-foreground">
                Loading recent chats…
              </div>
            ) : threads.length === 0 ? (
              <div className="px-3 py-8 text-center text-[12px] text-muted-foreground">
                No saved conversations yet. Send a message to start a thread.
              </div>
            ) : (
              threads.map((thread) => {
                const isActive = thread.id === activeThreadId;
                return (
                  <div
                    key={thread.id}
                    role="button"
                    tabIndex={0}
                    onClick={() => handleSelectThread(thread)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        handleSelectThread(thread);
                      }
                    }}
                    className={`group flex items-start justify-between gap-2 rounded-lg border px-3 py-2.5 text-left transition-colors cursor-pointer ${
                      isActive
                        ? 'border-border bg-accent text-foreground'
                        : 'border-transparent hover:bg-accent/50 text-foreground/90'
                    }`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5 min-w-0">
                        <span className="truncate text-[12.5px] font-medium leading-snug">
                          {thread.title}
                        </span>
                        <span
                          className={`shrink-0 rounded border px-1.5 py-0.5 font-mono text-[9px] uppercase tracking-wider leading-none ${
                            thread.source === 'cli'
                              ? 'border-foreground/30 bg-foreground/10 text-foreground'
                              : 'border-border bg-muted/50 text-muted-foreground'
                          }`}
                        >
                          {thread.source === 'cli' ? 'CLI' : 'Desktop'}
                        </span>
                      </div>
                      <div className="mt-1 flex items-center gap-1.5 font-mono text-[10px] text-muted-foreground tabular-nums">
                        {thread.repo_name && (
                          <span className="truncate max-w-[115px]">{thread.repo_name}</span>
                        )}
                        {thread.repo_name && <span>·</span>}
                        {thread.thread_key && (
                          <>
                            <span>{thread.thread_key}</span>
                            <span>·</span>
                          </>
                        )}
                        <span>{thread.message_count} msg</span>
                        <span>·</span>
                        <span>{thread.updated_at.slice(5, 16)}</span>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={(e) => handleDeleteThread(thread.id, e)}
                      aria-label={`Delete chat ${thread.title}`}
                      title="Delete chat"
                      className="mt-0.5 shrink-0 rounded p-1 text-muted-foreground opacity-0 transition-opacity hover:bg-destructive/10 hover:text-destructive group-hover:opacity-100 cursor-pointer"
                    >
                      <TrashIcon size={12} />
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </SheetPopup>
      </Sheet>
    </div>
  );
};
