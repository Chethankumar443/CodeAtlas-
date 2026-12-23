'use client';
import React from 'react';
import { CodeIcon } from '@primer/octicons-react';
import { Separator } from '@/components/ui/separator';
import { CodeBlock } from '@/components/ai-elements/code-block';
import { parseCitations } from '../../lib/copilot-utils';

interface MarkdownMessageProps {
  content: string;
  onOpenCitation?: (filePath: string, line: number) => void;
  className?: string;
}

type Block =
  | { type: 'heading'; level: number; text: string }
  | { type: 'code'; language: string; code: string }
  | { type: 'table'; headers: string[]; rows: string[][] }
  | { type: 'list'; ordered: boolean; items: string[] }
  | { type: 'blockquote'; text: string }
  | { type: 'hr' }
  | { type: 'paragraph'; text: string };

function isTableRow(line: string): boolean {
  const trimmed = line.trim();
  return trimmed.startsWith('|') && trimmed.includes('|', 1);
}

function isTableDivider(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes('-')) return false;
  const cells = trimmed
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .map((c) => c.trim());
  return cells.length >= 2 && cells.every((c) => /^:?-{2,}:?$/.test(c));
}

function splitTableCells(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .map((c) => c.trim());
}

function parseBlocks(raw: string): Block[] {
  const lines = raw.replace(/\r\n/g, '\n').split('\n');
  const blocks: Block[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    if (!trimmed) {
      i += 1;
      continue;
    }

    // Fenced code block (handles unclosed fences cleanly while streaming)
    const fenceMatch = trimmed.match(/^```([A-Za-z0-9_+-]*)/);
    if (fenceMatch) {
      const language = fenceMatch[1] || 'text';
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length && lines[i].trim().startsWith('```')) {
        i += 1;
      }
      blocks.push({ type: 'code', language, code: codeLines.join('\n') });
      continue;
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push({ type: 'hr' });
      i += 1;
      continue;
    }

    // Heading
    const headingMatch = trimmed.match(/^(#{1,4})\s+(.+)$/);
    if (headingMatch) {
      blocks.push({
        type: 'heading',
        level: headingMatch[1].length,
        text: headingMatch[2].trim(),
      });
      i += 1;
      continue;
    }

    // GFM Table
    if (isTableRow(line) && i + 1 < lines.length && isTableDivider(lines[i + 1])) {
      const headers = splitTableCells(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && isTableRow(lines[i])) {
        const cells = splitTableCells(lines[i]);
        if (cells.some((c) => c.length > 0)) {
          rows.push(cells);
        }
        i += 1;
      }
      blocks.push({ type: 'table', headers, rows });
      continue;
    }

    // Blockquote
    if (trimmed.startsWith('>')) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ''));
        i += 1;
      }
      blocks.push({ type: 'blockquote', text: quoteLines.join(' ') });
      continue;
    }

    // Unordered list
    if (/^[-*+]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
        items.push(lines[i].trim().replace(/^[-*+]\s+/, ''));
        i += 1;
      }
      blocks.push({ type: 'list', ordered: false, items });
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ''));
        i += 1;
      }
      blocks.push({ type: 'list', ordered: true, items });
      continue;
    }

    // Paragraph (coalesce contiguous plain lines)
    const paraLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !lines[i].trim().startsWith('```') &&
      !/^#{1,4}\s+/.test(lines[i].trim()) &&
      !lines[i].trim().startsWith('>') &&
      !/^\s*[-*+]\s+/.test(lines[i]) &&
      !/^\s*\d+\.\s+/.test(lines[i]) &&
      !/^(-{3,}|\*{3,}|_{3,})$/.test(lines[i].trim()) &&
      !(isTableRow(lines[i]) && i + 1 < lines.length && isTableDivider(lines[i + 1]))
    ) {
      paraLines.push(lines[i]);
      i += 1;
    }
    if (paraLines.length > 0) {
      blocks.push({ type: 'paragraph', text: paraLines.join('\n') });
    } else {
      i += 1;
    }
  }

  return blocks;
}

const INLINE_CITATION_EXACT =
  /^([A-Za-z0-9_.\-/\\]+\.(?:rs|ts|tsx|js|jsx|py|go|json|toml|md|css|html|yml|yaml|sql|sh)):(\d{1,6})$/;

function renderCitationsInText(
  text: string,
  onOpenCitation?: (filePath: string, line: number) => void,
  keyPrefix = 'c',
): React.ReactNode {
  if (!onOpenCitation) return text;
  const segments = parseCitations(text);
  return segments.map((seg, i) => {
    if (seg.type === 'text') {
      return <React.Fragment key={`${keyPrefix}-${i}`}>{seg.text}</React.Fragment>;
    }
    return (
      <button
        key={`${keyPrefix}-${i}`}
        type="button"
        onClick={() => onOpenCitation(seg.filePath, seg.line)}
        title={`Preview ${seg.filePath} around line ${seg.line}`}
        className="mx-0.5 inline-flex items-center gap-1 rounded-md border border-sky-500/30 bg-sky-500/10 px-1.5 py-0.5 font-mono text-[11px] font-medium text-sky-700 transition-colors hover:bg-sky-500/20 dark:text-sky-300 cursor-pointer align-baseline"
      >
        <CodeIcon size={10.5} className="shrink-0 opacity-80" />
        <span>
          {seg.filePath}:{seg.line}
        </span>
      </button>
    );
  });
}

function renderInline(
  text: string,
  onOpenCitation?: (filePath: string, line: number) => void,
): React.ReactNode {
  // Tokenize inline code, bold, italic, and markdown links
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*\n]+\*|\[[^\]]+\]\(https?:\/\/[^)]+\))/g;
  const parts = text.split(pattern);

  return parts.map((part, idx) => {
    if (!part) return null;

    // Inline code (`...`)
    if (part.startsWith('`') && part.endsWith('`') && part.length >= 2) {
      const inner = part.slice(1, -1);
      const citeMatch = inner.match(INLINE_CITATION_EXACT);
      if (citeMatch && onOpenCitation) {
        const fp = citeMatch[1];
        const ln = Number(citeMatch[2]);
        return (
          <button
            key={idx}
            type="button"
            onClick={() => onOpenCitation(fp, ln)}
            title={`Preview ${fp} around line ${ln}`}
            className="mx-0.5 inline-flex items-center gap-1 rounded-md border border-sky-500/30 bg-sky-500/10 px-1.5 py-0.5 font-mono text-[11px] font-medium text-sky-700 transition-colors hover:bg-sky-500/20 dark:text-sky-300 cursor-pointer align-baseline"
          >
            <CodeIcon size={10.5} className="shrink-0 opacity-80" />
            <span>
              {fp}:{ln}
            </span>
          </button>
        );
      }
      return (
        <code
          key={idx}
          className="rounded border border-border/70 bg-muted/75 px-1.5 py-0.5 font-mono text-[11.5px] text-violet-700 dark:text-violet-300"
        >
          {inner}
        </code>
      );
    }

    // Bold (**...**)
    if (part.startsWith('**') && part.endsWith('**') && part.length >= 4) {
      return (
        <strong key={idx} className="font-semibold text-foreground">
          {renderInline(part.slice(2, -2), onOpenCitation)}
        </strong>
      );
    }

    // Italic (*...*)
    if (part.startsWith('*') && part.endsWith('*') && part.length >= 3) {
      return (
        <em key={idx} className="italic text-foreground/95">
          {renderInline(part.slice(1, -1), onOpenCitation)}
        </em>
      );
    }

    // External link [label](url)
    const linkMatch = part.match(/^\[([^\]]+)\]\((https?:\/\/[^)]+)\)$/);
    if (linkMatch) {
      return (
        <a
          key={idx}
          href={linkMatch[2]}
          target="_blank"
          rel="noopener noreferrer"
          className="font-medium text-sky-600 underline decoration-sky-500/40 underline-offset-2 hover:text-sky-500 dark:text-sky-400"
        >
          {linkMatch[1]}
        </a>
      );
    }

    return (
      <React.Fragment key={idx}>
        {renderCitationsInText(part, onOpenCitation, `t-${idx}`)}
      </React.Fragment>
    );
  });
}

export const MarkdownMessage: React.FC<MarkdownMessageProps> = ({
  content,
  onOpenCitation,
  className = '',
}) => {
  const blocks = parseBlocks(content);

  return (
    <div className={`space-y-3 text-[13px] leading-[1.65] text-foreground/90 ${className}`}>
      {blocks.map((block, idx) => {
        switch (block.type) {
          case 'heading': {
            if (block.level === 1) {
              return (
                <h1
                  key={idx}
                  className="border-b border-border pb-1.5 pt-2 text-[16px] font-semibold tracking-tight text-foreground"
                >
                  {renderInline(block.text, onOpenCitation)}
                </h1>
              );
            }
            if (block.level === 2) {
              return (
                <h2
                  key={idx}
                  className="border-b border-border/60 pb-1 pt-2 text-[14.5px] font-semibold tracking-tight text-foreground"
                >
                  {renderInline(block.text, onOpenCitation)}
                </h2>
              );
            }
            if (block.level === 3) {
              return (
                <h3
                  key={idx}
                  className="pt-1.5 text-[13.5px] font-semibold tracking-tight text-foreground"
                >
                  {renderInline(block.text, onOpenCitation)}
                </h3>
              );
            }
            return (
              <h4 key={idx} className="pt-1 text-[12.5px] font-semibold text-foreground/95">
                {renderInline(block.text, onOpenCitation)}
              </h4>
            );
          }

          case 'code':
            return (
              <CodeBlock
                key={idx}
                code={block.code}
                language={block.language}
                showLineNumbers
              />
            );

          case 'table':
            return (
              <div
                key={idx}
                className="my-3 overflow-x-auto rounded-lg border border-border bg-card/70"
              >
                <table className="w-full border-collapse text-left text-[12px]">
                  <thead>
                    <tr className="border-b border-border bg-muted/60">
                      {block.headers.map((header, hIdx) => (
                        <th
                          key={hIdx}
                          className="px-3 py-2 font-mono text-[11px] font-semibold text-foreground"
                        >
                          {renderInline(header, onOpenCitation)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border/70">
                    {block.rows.map((row, rIdx) => (
                      <tr
                        key={rIdx}
                        className="transition-colors hover:bg-muted/35"
                      >
                        {block.headers.map((_, cIdx) => (
                          <td key={cIdx} className="px-3 py-2 align-top text-foreground/90">
                            {renderInline(row[cIdx] ?? '', onOpenCitation)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );

          case 'list': {
            const ListTag = block.ordered ? 'ol' : 'ul';
            return (
              <ListTag
                key={idx}
                className={`space-y-1.5 pl-5 ${
                  block.ordered ? 'list-decimal' : 'list-disc'
                } marker:text-muted-foreground`}
              >
                {block.items.map((item, iIdx) => (
                  <li key={iIdx} className="pl-1 leading-[1.6]">
                    {renderInline(item, onOpenCitation)}
                  </li>
                ))}
              </ListTag>
            );
          }

          case 'blockquote':
            return (
              <blockquote
                key={idx}
                className="rounded-r-md border-l-2 border-violet-500/60 bg-muted/40 px-3.5 py-2 text-[12.5px] text-muted-foreground"
              >
                {renderInline(block.text, onOpenCitation)}
              </blockquote>
            );

          case 'hr':
            return <Separator key={idx} className="my-3" />;

          case 'paragraph':
            return (
              <p key={idx} className="whitespace-pre-line leading-[1.65]">
                {renderInline(block.text, onOpenCitation)}
              </p>
            );
        }
      })}
    </div>
  );
};
