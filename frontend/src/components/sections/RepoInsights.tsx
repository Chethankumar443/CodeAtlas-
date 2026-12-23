'use client';
import React, { useCallback, useEffect, useState } from 'react';
import {
  CopyIcon,
  CheckIcon,
  CommentDiscussionIcon,
  DownloadIcon,
  FileIcon,
  GitBranchIcon,
  ShieldCheckIcon,
  PackageIcon,
  CodeIcon,
  SyncIcon,
  AlertIcon,
} from '@primer/octicons-react';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { Tabs, TabsList, TabsTab, TabsPanel } from '@/components/ui/tabs';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Progress } from '@/components/ui/progress';
import { SegmentedControl, SegmentedControlItem } from '@/components/ui/segmented-control';
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle, EmptyDescription } from '@/components/ui/empty';
import { AgentThinking } from '@/components/ui/agent-thinking';
import { MarkdownMessage } from '@/components/ai-elements/markdown-message';
import {
  ApiService,
  type BlastRadiusReport,
  type DependencyItem,
  type RedactionItem,
} from '../../lib/api';
import type { RepositoryAnalysis } from '../../types';

interface RepoInsightsProps {
  analysis: RepositoryAnalysis | null;
  onOpenChatWithPrompt: (prompt: string) => void;
}

function formatRepoSlug(owner?: string, name?: string): string {
  const n = (name || '').trim();
  if (!n) return owner || '';
  if (n.includes('/')) return n;
  return owner ? `${owner}/${n}` : n;
}

function classifyLicenseBadge(spdx?: string): { risk: 'Permissive' | 'Copyleft' | 'Unknown'; variant: 'success' | 'warning' | 'secondary' } {
  const upper = (spdx || '').trim().toUpperCase();
  if (!upper || upper === 'UNKNOWN' || upper === 'NONE' || upper === 'NOASSERTION') {
    return { risk: 'Unknown', variant: 'secondary' };
  }
  if (['AGPL', 'GPL', 'LGPL', 'MPL', 'EUPL', 'SSPL', 'CC-BY-SA', 'CDDL', 'EPL'].some((m) => upper.includes(m))) {
    return { risk: 'Copyleft', variant: 'warning' };
  }
  if (['MIT', 'APACHE', 'BSD', 'ISC', 'UNLICENSE', '0BSD', 'ZLIB', 'CC0'].some((m) => upper.includes(m))) {
    return { risk: 'Permissive', variant: 'success' };
  }
  return { risk: 'Unknown', variant: 'secondary' };
}

export const RepoInsights: React.FC<RepoInsightsProps> = ({ analysis, onOpenChatWithPrompt }) => {
  const [promptText, setPromptText] = useState('');
  const [loadingPrompt, setLoadingPrompt] = useState(false);
  const [copied, setCopied] = useState(false);
  const [exportStatus, setExportStatus] = useState<string | null>(null);
  const [exporting, setExporting] = useState<'pdf' | 'markdown' | 'agents_md' | 'cursorrules' | 'claude_md' | null>(null);
  const [blueprintView, setBlueprintView] = useState<'formatted' | 'raw'>('formatted');
  const [blastReport, setBlastReport] = useState<BlastRadiusReport | null>(null);
  const [loadingBlast, setLoadingBlast] = useState(false);

  const loadBlastRadius = useCallback(async (sid: number) => {
    setLoadingBlast(true);
    try {
      const report = await ApiService.computeBlastRadius(sid);
      setBlastReport(report);
    } catch {
      setBlastReport(null);
    } finally {
      setLoadingBlast(false);
    }
  }, []);

  useEffect(() => {
    if (!analysis) {
      setPromptText('');
      setBlastReport(null);
      return;
    }
    const sid = Number(analysis.sessionId ?? analysis.id);
    if (Number.isFinite(sid) && sid > 0) {
      loadBlastRadius(sid);
    }
    if ((analysis as any).recreationPrompt) {
      setPromptText((analysis as any).recreationPrompt);
      return;
    }
    if (!sid) return;
    setLoadingPrompt(true);
    ApiService.getRecreationPrompt(String(sid))
      .then((res: any) => {
        setPromptText(res.content || res.generated_prompt || res.prompt || '');
      })
      .catch(() => {
        setPromptText(
          `# Recreation Blueprint — ${analysis.name}\n\nNo saved prompt text was returned for this session.`,
        );
      })
      .finally(() => setLoadingPrompt(false));
  }, [analysis, loadBlastRadius]);

  const handleCopy = async () => {
    if (!promptText) return;
    try {
      await navigator.clipboard.writeText(promptText);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {}
  };

  const handleExport = async (format: 'pdf' | 'markdown' | 'agents_md' | 'cursorrules' | 'claude_md') => {
    if (!analysis) return;
    const sid = String(analysis.sessionId ?? analysis.id);
    setExporting(format);
    setExportStatus(null);
    try {
      const res = await ApiService.exportPrompt(sid, format);
      setExportStatus(
        res.path
          ? `Saved ${res.filename} to ${res.path}`
          : `Exported ${res.filename}`,
      );
    } catch (err: any) {
      const msg = typeof err === 'string' ? err : err?.message || 'unknown error';
      setExportStatus(`Export failed: ${msg}`);
    } finally {
      setExporting(null);
    }
  };

  if (!analysis) {
    return (
      <Empty>
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <GitBranchIcon size={18} />
          </EmptyMedia>
          <EmptyTitle>No repository loaded</EmptyTitle>
          <EmptyDescription>
            Run an analysis or select a session from History to inspect its blueprint.
          </EmptyDescription>
        </EmptyHeader>
      </Empty>
    );
  }

  const redactions: RedactionItem[] = (analysis as any).redactions ?? [];
  const dependencies: DependencyItem[] = (analysis as any).dependencies ?? [];
  const estimatedTokens: number = (analysis as any).estimatedTokens ?? 0;
  const secretWarnings: number = (analysis as any).secretWarnings ?? redactions.length;

  return (
    <div className="flex flex-1 flex-col overflow-hidden bg-background">
      {/* Body */}
      <div className="flex-1 overflow-y-auto px-6 py-5 gris-rise">
        <div className="mx-auto flex max-w-[960px] flex-col gap-4">
          {/* Compact Repo Summary & Export Toolbar Card */}
          <div className="flex flex-col gap-3 rounded-xl border border-border bg-card/70 px-4 py-3.5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="min-w-0">
                <h2 className="truncate font-mono text-[14px] font-semibold tracking-tight text-foreground">
                  {formatRepoSlug(analysis.owner, analysis.name)}
                </h2>
                <p className="truncate font-mono text-[11px] text-muted-foreground">
                  {analysis.url}
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => handleExport('agents_md')}
                  disabled={exporting !== null}
                  title="Export ready-to-use AGENTS.md with Local Redaction Certificate"
                >
                  <CodeIcon size={12} />
                  <span>{exporting === 'agents_md' ? 'Exporting…' : 'AGENTS.md'}</span>
                </Button>
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => handleExport('cursorrules')}
                  disabled={exporting !== null}
                  title="Export .cursorrules preset for Cursor IDE"
                >
                  <CodeIcon size={12} />
                  <span>{exporting === 'cursorrules' ? 'Exporting…' : '.cursorrules'}</span>
                </Button>
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => handleExport('claude_md')}
                  disabled={exporting !== null}
                  title="Export CLAUDE.md preset for Claude Code"
                >
                  <CodeIcon size={12} />
                  <span>{exporting === 'claude_md' ? 'Exporting…' : 'CLAUDE.md'}</span>
                </Button>
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => handleExport('markdown')}
                  disabled={exporting !== null}
                >
                  <FileIcon size={12} />
                  <span>{exporting === 'markdown' ? 'Exporting…' : 'Markdown'}</span>
                </Button>
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => handleExport('pdf')}
                  disabled={exporting !== null}
                >
                  <DownloadIcon size={12} />
                  <span>{exporting === 'pdf' ? 'Exporting…' : 'PDF'}</span>
                </Button>
                <Button size="xs" onClick={() => onOpenChatWithPrompt(promptText)}>
                  <CommentDiscussionIcon size={12} />
                  <span>Open in Copilot</span>
                </Button>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-x-5 gap-y-1.5 border-t border-border/70 pt-2.5 font-mono text-[11.5px] tabular-nums">
              <div className="flex items-center gap-2">
                <span className="text-muted-foreground">Language</span>
                <span className="font-medium text-foreground">{analysis.primaryLanguage || 'Unknown'}</span>
              </div>
              <div className="flex items-center gap-2">
                <span className="text-muted-foreground">Files</span>
                <span className="font-medium text-foreground">{analysis.fileCount ?? 0}</span>
              </div>
              <div className="flex items-center gap-2">
                <span className="text-muted-foreground">License</span>
                <span className="font-medium text-foreground">
                  {blastReport?.license_spdx || (typeof analysis.license === 'string' ? analysis.license : analysis.license?.spdxId) || 'unknown'}
                </span>
                {(() => {
                  const spdx = blastReport?.license_spdx || (typeof analysis.license === 'string' ? analysis.license : analysis.license?.spdxId);
                  const badge = classifyLicenseBadge(spdx);
                  const riskLabel = blastReport?.license_risk || badge.risk;
                  return (
                    <Badge variant={badge.variant} className="px-1.5 py-0 font-mono text-[9.5px]">
                      {riskLabel}
                    </Badge>
                  );
                })()}
              </div>
              <div className="flex items-center gap-2">
                <span className="text-muted-foreground">Branch</span>
                <span className="font-medium text-foreground">{analysis.branch || 'main'}</span>
              </div>
              {estimatedTokens > 0 && (
                <div className="flex items-center gap-2">
                  <span className="text-muted-foreground">Context</span>
                  <span className="font-medium text-foreground">~{estimatedTokens.toLocaleString()} tok</span>
                </div>
              )}
              <div className="flex items-center gap-2">
                <span className="text-muted-foreground">Redacted</span>
                <span className={secretWarnings > 0 ? 'font-medium text-amber-500' : 'font-medium text-emerald-500'}>
                  {secretWarnings}
                </span>
              </div>
            </div>
          </div>

          {exportStatus && (
            <Alert variant="success">
              <AlertDescription className="truncate font-mono text-[11.5px]">{exportStatus}</AlertDescription>
            </Alert>
          )}

          <Tabs defaultValue="blueprint" className="flex flex-col gap-3">
            <div className="flex items-center justify-between gap-2">
              <TabsList variant="underline">
                <TabsTab value="blueprint">Blueprint</TabsTab>
                <TabsTab value="blast-radius">
                  Blast Radius &amp; Risk{blastReport ? ` (${blastReport.impacted_modules.length})` : ''}
                </TabsTab>
                <TabsTab value="redactions">
                  Redaction Manifest ({redactions.length})
                </TabsTab>
                <TabsTab value="dependencies">
                  Dependencies ({dependencies.length})
                </TabsTab>
                <TabsTab value="languages">Languages</TabsTab>
              </TabsList>

              <div className="flex items-center gap-2">
                <SegmentedControl size="sm" role="radiogroup" aria-label="Blueprint view mode">
                  <SegmentedControlItem
                    role="radio"
                    aria-checked={blueprintView === 'formatted'}
                    data-checked={blueprintView === 'formatted' ? '' : undefined}
                    onClick={() => setBlueprintView('formatted')}
                    className="text-[11px] sm:h-6"
                  >
                    Formatted
                  </SegmentedControlItem>
                  <SegmentedControlItem
                    role="radio"
                    aria-checked={blueprintView === 'raw'}
                    data-checked={blueprintView === 'raw' ? '' : undefined}
                    onClick={() => setBlueprintView('raw')}
                    className="text-[11px] sm:h-6"
                  >
                    Raw
                  </SegmentedControlItem>
                </SegmentedControl>
                <Button variant="outline" size="xs" onClick={handleCopy} disabled={!promptText}>
                  {copied ? <CheckIcon size={12} className="text-emerald-500" /> : <CopyIcon size={12} />}
                  <span>{copied ? 'Copied' : 'Copy'}</span>
                </Button>
              </div>
            </div>

            <TabsPanel value="blueprint">
              <div className="overflow-hidden rounded-lg border border-border bg-card">
                {loadingPrompt ? (
                  <div className="flex items-center justify-center py-16">
                    <AgentThinking label="Loading blueprint from SQLite…" state="working" compact />
                  </div>
                ) : blueprintView === 'formatted' ? (
                  <div className="max-h-[600px] overflow-auto p-6">
                    <MarkdownMessage content={promptText || 'No blueprint content available.'} />
                  </div>
                ) : (
                  <pre className="max-h-[560px] overflow-auto whitespace-pre-wrap break-words p-5 font-mono text-[12px] leading-[1.65] text-foreground">
                    {promptText || 'No blueprint content available.'}
                  </pre>
                )}
              </div>
            </TabsPanel>

            <TabsPanel value="blast-radius">
              <div className="flex flex-col gap-4 rounded-lg border border-border bg-card p-5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-[13px] font-medium text-foreground">Offline Blast-Radius &amp; License Audit</span>
                    {blastReport && (
                      <Badge variant="outline" className="font-mono text-[10px]">
                        {blastReport.diff_source === 'working_tree'
                          ? 'Working Tree Diff'
                          : blastReport.diff_source === 'last_commit'
                            ? 'Last Commit (HEAD~1..HEAD)'
                            : 'Graph Snapshot'}
                      </Badge>
                    )}
                  </div>
                  <Button
                    variant="outline"
                    size="xs"
                    disabled={loadingBlast}
                    onClick={() => {
                      const sid = Number(analysis.sessionId ?? analysis.id);
                      if (Number.isFinite(sid) && sid > 0) loadBlastRadius(sid);
                    }}
                  >
                    <SyncIcon size={12} className={loadingBlast ? 'animate-spin' : ''} />
                    <span>{loadingBlast ? 'Scanning…' : 'Refresh diff'}</span>
                  </Button>
                </div>

                {loadingBlast && !blastReport ? (
                  <div className="py-8">
                    <AgentThinking label="Computing git diff blast radius from SQLite graph…" state="working" compact />
                  </div>
                ) : blastReport ? (
                  <div className="flex flex-col gap-4">
                    <div className="grid gap-3 sm:grid-cols-2">
                      <div className="rounded-md border border-border bg-background/60 p-3">
                        <div className="flex items-center justify-between gap-2">
                          <span className="font-mono text-[11px] text-muted-foreground">License Risk</span>
                          <Badge
                            variant={classifyLicenseBadge(blastReport.license_spdx).variant}
                            className="font-mono text-[10px]"
                          >
                            {blastReport.license_spdx} · {blastReport.license_risk}
                          </Badge>
                        </div>
                        <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">
                          {blastReport.license_note}
                        </p>
                      </div>
                      <div className="rounded-md border border-border bg-background/60 p-3">
                        <div className="flex items-center justify-between gap-2">
                          <span className="font-mono text-[11px] text-muted-foreground">Diff Secret Scan</span>
                          <Badge
                            variant={blastReport.secret_warnings_in_diff > 0 ? 'warning' : 'success'}
                            className="font-mono text-[10px]"
                          >
                            {blastReport.secret_warnings_in_diff} findings
                          </Badge>
                        </div>
                        <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">
                          {blastReport.secret_warnings_in_diff > 0
                            ? 'Potential credential patterns detected in diff — review before pushing.'
                            : '0 secret patterns matched across local diff lines.'}
                        </p>
                      </div>
                    </div>

                    <div>
                      <div className="mb-2 font-mono text-[11px] font-medium uppercase tracking-wider text-muted-foreground">
                        Changed Files ({blastReport.changed_files.length})
                      </div>
                      {blastReport.changed_files.length === 0 ? (
                        <p className="text-[12px] text-muted-foreground">
                          {blastReport.diff_source === 'graph_snapshot'
                            ? 'Remote GitHub snapshot — analyze a local git repository folder to compute live branch/working-tree diffs.'
                            : 'Working tree and recent commit have no tracked file changes.'}
                        </p>
                      ) : (
                        <div className="divide-y divide-border rounded-md border border-border font-mono text-[11.5px]">
                          {blastReport.changed_files.map((item, idx) => (
                            <div key={`${item.path}-${idx}`} className="flex items-center justify-between gap-2 px-3 py-2">
                              <span className="truncate text-foreground">{item.path}</span>
                              <Badge variant="outline" className="shrink-0 font-mono text-[9.5px]">
                                {item.status}
                              </Badge>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>

                    <div>
                      <div className="mb-2 font-mono text-[11px] font-medium uppercase tracking-wider text-muted-foreground">
                        Impacted Downstream Modules ({blastReport.impacted_modules.length})
                      </div>
                      {blastReport.impacted_modules.length === 0 ? (
                        <div className="flex items-center gap-2 text-[12px] text-muted-foreground">
                          <ShieldCheckIcon size={14} className="text-emerald-500 shrink-0" />
                          <span>No downstream importers in the local Code Graph are affected by these changes.</span>
                        </div>
                      ) : (
                        <div className="divide-y divide-border rounded-md border border-border font-mono text-[11.5px]">
                          {blastReport.impacted_modules.map((mod, idx) => (
                            <div key={`${mod.file}-${idx}`} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                              <div className="flex items-center gap-2 min-w-0">
                                <AlertIcon size={12} className="text-amber-500 shrink-0" />
                                <span className="truncate font-medium text-foreground">{mod.file}</span>
                              </div>
                              <span className="truncate text-[11px] text-muted-foreground">{mod.reason}</span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>
                ) : (
                  <p className="text-[12px] text-muted-foreground">
                    Blast-radius diff analysis is available in the desktop runtime.
                  </p>
                )}
              </div>
            </TabsPanel>

            <TabsPanel value="redactions">
              <div className="rounded-lg border border-border bg-card p-5">
                {redactions.length === 0 ? (
                  <div className="flex items-center gap-2.5 text-[12.5px] text-muted-foreground">
                    <ShieldCheckIcon size={16} className="text-emerald-500 shrink-0" />
                    <span>
                      Verified clean — 0 secret patterns matched across 15 local redaction rules.
                    </span>
                  </div>
                ) : (
                  <div className="divide-y divide-border font-mono text-[12px]">
                    {redactions.map((item, idx) => (
                      <div key={idx} className="flex flex-wrap items-center justify-between gap-2 py-2.5">
                        <div className="min-w-0">
                          <span className="font-medium text-foreground">
                            {item.file}:{item.line}
                          </span>
                          <span className="ml-2 rounded bg-amber-500/15 px-1.5 py-0.5 text-[10.5px] text-amber-500">
                            {item.rule}
                          </span>
                        </div>
                        <span className="truncate text-[11px] text-muted-foreground">
                          {item.preview}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </TabsPanel>

            <TabsPanel value="dependencies">
              <div className="rounded-lg border border-border bg-card p-5">
                {dependencies.length === 0 ? (
                  <div className="flex items-center gap-2.5 text-[12.5px] text-muted-foreground">
                    <PackageIcon size={15} className="shrink-0" />
                    <span>No standard dependency manifests (package.json, Cargo.toml, requirements.txt, go.mod) recorded for this session.</span>
                  </div>
                ) : (
                  <div className="divide-y divide-border font-mono text-[12px]">
                    {dependencies.map((dep, idx) => (
                      <div key={`${dep.name}-${idx}`} className="flex items-center justify-between gap-3 py-2">
                        <span className="truncate font-medium text-foreground">{dep.name}</span>
                        <div className="flex items-center gap-3 shrink-0 text-[11px] text-muted-foreground">
                          <span>{dep.version}</span>
                          <span className="opacity-60">{dep.source}</span>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </TabsPanel>

            <TabsPanel value="languages">
              <div className="rounded-lg border border-border bg-card p-5">
                {analysis.languages.length === 0 ? (
                  <p className="text-[12.5px] text-muted-foreground">No language breakdown recorded.</p>
                ) : (
                  <div className="flex flex-col gap-4">
                    {analysis.languages.map((lang) => (
                      <div key={lang.name} className="flex flex-col gap-1.5">
                        <div className="flex items-center justify-between text-[12.5px] tabular-nums">
                          <span className="font-medium text-foreground">{lang.name}</span>
                          <span className="font-mono text-[11.5px] text-muted-foreground">
                            {lang.percentage.toFixed(1)}%
                          </span>
                        </div>
                        <Progress value={Math.max(2, Math.min(100, lang.percentage))} />
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </TabsPanel>
          </Tabs>
        </div>
      </div>
    </div>
  );
};
