export type CitationSegment =
  | { type: 'text'; text: string }
  | { type: 'citation'; filePath: string; line: number; raw: string };

export interface PreSendEstimate {
  tier: 0 | 1 | 2;
  label: string;
  estimatedTokens: number;
}

const CITATION_REGEX =
  /`?([A-Za-z0-9_./-]+\.(?:rs|ts|tsx|js|jsx|mjs|py|go|java|kt|cs|cpp|c|h|hpp|rb|php|css|scss|html|json|toml|md|yml|yaml)):(\d{1,6})`?/g;

/**
 * Splits assistant markdown/text into plain text segments and clickable file:line citations.
 */
export function parseCitations(text: string): CitationSegment[] {
  if (!text) return [];
  const segments: CitationSegment[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  CITATION_REGEX.lastIndex = 0;

  while ((match = CITATION_REGEX.exec(text)) !== null) {
    const start = match.index;
    const raw = match[0];
    const filePath = match[1];
    const line = Number(match[2]);

    // Ignore scheme-prefixed URIs
    const before = text.slice(Math.max(0, start - 8), start);
    if (before.includes('://')) {
      continue;
    }

    if (start > lastIndex) {
      segments.push({ type: 'text', text: text.slice(lastIndex, start) });
    }
    segments.push({
      type: 'citation',
      filePath,
      line: Number.isFinite(line) && line > 0 ? line : 1,
      raw,
    });
    lastIndex = start + raw.length;
  }

  if (lastIndex < text.length) {
    segments.push({ type: 'text', text: text.slice(lastIndex) });
  }
  return segments;
}

/**
 * Predicts which 3-Tier Query Router path a prompt will take before sending.
 */
export function predictQueryRoute(question: string): PreSendEstimate {
  const q = question.trim().toLowerCase();
  const promptTokens = Math.max(0, Math.ceil(question.trim().length / 4));

  if (!q) {
    return { tier: 0, label: 'Local Graph Ready', estimatedTokens: 0 };
  }

  if (
    q.startsWith('list symbols') ||
    q.startsWith('show symbols') ||
    q.startsWith('list functions') ||
    q.startsWith('where is ') ||
    q.startsWith('find symbol ') ||
    q.startsWith('locate ') ||
    q.includes('who imports') ||
    q.includes('what imports') ||
    q.includes('depends on')
  ) {
    return {
      tier: 0,
      label: 'Tier 0 · Local Graph · 0 tok',
      estimatedTokens: 0,
    };
  }

  const looksBroad =
    q.includes('summarize') ||
    q.includes('overall architecture') ||
    q.includes('entire repo') ||
    q.includes('port this codebase') ||
    q.includes('full blueprint');

  if (looksBroad) {
    return {
      tier: 2,
      label: `Tier 2 · Blueprint · ~${(2400 + promptTokens).toLocaleString()} tok`,
      estimatedTokens: 2400 + promptTokens,
    };
  }

  return {
    tier: 1,
    label: `Tier 1 · Micro-Slice · ~${(900 + promptTokens).toLocaleString()} tok`,
    estimatedTokens: 900 + promptTokens,
  };
}
