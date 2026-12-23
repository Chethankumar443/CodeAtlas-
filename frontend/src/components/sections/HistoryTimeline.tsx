'use client';
import React, { useEffect, useState } from 'react';
import {
  SearchIcon,
  TrashIcon,
  HistoryIcon,
  SyncIcon,
  ArrowUpRightIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from '@/components/ui/table';
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle, EmptyDescription } from '@/components/ui/empty';
import { AgentThinking } from '@/components/ui/agent-thinking';
import { ApiService } from '../../lib/api';
import type { SessionHistoryItem } from '../../types';

interface HistoryTimelineProps {
  onSelectHistoryItem: (item: SessionHistoryItem) => void;
}

function formatRepoSlug(owner?: string, name?: string): string {
  const n = (name || '').trim();
  if (!n) return owner || '';
  if (n.includes('/')) return n;
  return owner ? `${owner}/${n}` : n;
}

export const HistoryTimeline: React.FC<HistoryTimelineProps> = ({ onSelectHistoryItem }) => {
  const [items, setItems] = useState<SessionHistoryItem[]>([]);
  const [query, setQuery] = useState('');
  const [loading, setLoading] = useState(true);

  const loadHistory = (search?: string) => {
    setLoading(true);
    ApiService.getHistory(search)
      .then((rows: any[]) => {
        const normalized: SessionHistoryItem[] = (Array.isArray(rows) ? rows : []).map((r) => {
          const url = r.repoUrl || r.repo_url || '';
          const parts = url.split('/').filter(Boolean);
          const rawRepoName = r.repoName || r.repo_name || 'repository';
          const cleanRepoName = rawRepoName.includes('/')
            ? rawRepoName.split('/').pop() || rawRepoName
            : rawRepoName;
          const owner =
            r.owner ||
            (rawRepoName.includes('/')
              ? rawRepoName.split('/')[0]
              : parts.length >= 2
                ? parts[parts.length - 2]
                : '');
          return {
            id: String(r.id),
            sessionId: Number(r.id) || undefined,
            repoUrl: url,
            repoName: cleanRepoName,
            owner,
            language: r.language || 'Unknown',
            fileCount: r.fileCount ?? r.file_count ?? 0,
            licenseSpdx: r.license || r.source_license || 'unknown',
            timestamp: r.createdAt || r.created_at || '',
            status: r.status || 'completed',
            recreationPromptSnippet: (r.generated_prompt || '').slice(0, 120),
          } as SessionHistoryItem;
        });
        setItems(normalized);
      })
      .catch(() => setItems([]))
      .finally(() => setLoading(false));
  };

  useEffect(() => {
    loadHistory();
  }, []);

  const handleDelete = async (e: React.MouseEvent, id: string) => {
    e.stopPropagation();
    try {
      await ApiService.deleteSession(id);
      setItems((prev) => prev.filter((item) => item.id !== id));
    } catch {}
  };

  const filtered = items.filter((item) => {
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      item.repoName.toLowerCase().includes(q) ||
      item.owner.toLowerCase().includes(q) ||
      item.language.toLowerCase().includes(q)
    );
  });

  return (
    <div className="flex flex-1 flex-col overflow-hidden bg-background">
      {/* Compact Header */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-6 py-3">
        <div className="flex items-baseline gap-2.5">
          <h2 className="text-[14px] font-semibold tracking-tight text-foreground">History</h2>
          <span className="font-mono text-[11px] text-muted-foreground tabular-nums">
            {filtered.length} {filtered.length === 1 ? 'session' : 'sessions'}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <div className="relative w-[220px]">
            <SearchIcon
              size={13}
              className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted-foreground"
            />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter repositories…"
              size="sm"
              className="pl-7.5"
            />
          </div>
          <Button
            variant="outline"
            size="icon-sm"
            onClick={() => loadHistory(query)}
            title="Refresh"
          >
            <SyncIcon size={13} className={loading ? 'animate-spin' : ''} />
          </Button>
        </div>
      </div>

      {/* Table */}
      <div className="flex-1 overflow-y-auto px-6 py-5 gris-rise">
        <div className="mx-auto max-w-[960px]">
          <div className="overflow-hidden rounded-lg border border-border bg-card">
            {loading ? (
              <div className="flex items-center justify-center py-16">
                <AgentThinking label="Loading indexed sessions…" state="searching" compact />
              </div>
            ) : filtered.length === 0 ? (
              <Empty>
                <EmptyHeader>
                  <EmptyMedia variant="icon">
                    <HistoryIcon size={18} />
                  </EmptyMedia>
                  <EmptyTitle>No sessions found</EmptyTitle>
                  <EmptyDescription>
                    {query
                      ? 'Clear your filter to view all indexed repositories.'
                      : 'Analyze a repository to populate local history.'}
                  </EmptyDescription>
                </EmptyHeader>
              </Empty>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Repository</TableHead>
                    <TableHead>Language</TableHead>
                    <TableHead className="text-right">Files</TableHead>
                    <TableHead>License</TableHead>
                    <TableHead>Indexed</TableHead>
                    <TableHead className="w-[44px]" />
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {filtered.map((item) => (
                    <TableRow
                      key={item.id}
                      onClick={() => onSelectHistoryItem(item)}
                      className="group cursor-pointer"
                    >
                      <TableCell>
                        <div className="flex items-center gap-1.5 font-mono text-[12.5px] font-medium text-foreground">
                          <span>{formatRepoSlug(item.owner, item.repoName)}</span>
                          <ArrowUpRightIcon
                            size={12}
                            className="text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100"
                          />
                        </div>
                      </TableCell>
                      <TableCell className="text-[12.5px] text-muted-foreground">
                        {item.language}
                      </TableCell>
                      <TableCell className="text-right font-mono text-[12px] text-muted-foreground tabular-nums">
                        {item.fileCount}
                      </TableCell>
                      <TableCell className="font-mono text-[11.5px] text-muted-foreground">
                        {item.licenseSpdx || 'unknown'}
                      </TableCell>
                      <TableCell className="font-mono text-[11.5px] text-muted-foreground tabular-nums">
                        {item.timestamp || '—'}
                      </TableCell>
                      <TableCell className="text-right">
                        <Button
                          variant="ghost"
                          size="icon-xs"
                          className="text-muted-foreground opacity-0 transition-opacity hover:text-destructive group-hover:opacity-100 focus-visible:opacity-100"
                          onClick={(e) => handleDelete(e, item.id)}
                          title="Delete session"
                        >
                          <TrashIcon size={13} />
                        </Button>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
