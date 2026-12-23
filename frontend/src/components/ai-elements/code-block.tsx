'use client';
import React, { useState } from 'react';
import { CheckIcon, CopyIcon, CodeIcon } from '@primer/octicons-react';

interface CodeBlockProps {
  code: string;
  language?: string;
  showLineNumbers?: boolean;
  highlightLine?: number;
  startLine?: number;
  maxHeightClass?: string;
}

type TokenType = 'plain' | 'comment' | 'string' | 'keyword' | 'type' | 'number' | 'func';

interface Token {
  type: TokenType;
  text: string;
}

const KEYWORDS = new Set([
  'as', 'async', 'await', 'break', 'case', 'catch', 'class', 'const', 'continue', 'crate',
  'default', 'def', 'del', 'do', 'elif', 'else', 'enum', 'export', 'extends', 'extern',
  'finally', 'fn', 'for', 'from', 'func', 'function', 'go', 'if', 'impl', 'import', 'in',
  'interface', 'is', 'lambda', 'let', 'loop', 'match', 'mod', 'move', 'mut', 'new', 'not',
  'or', 'package', 'pass', 'pub', 'raise', 'ref', 'return', 'self', 'Self', 'static',
  'struct', 'super', 'switch', 'throw', 'trait', 'try', 'type', 'typeof', 'unsafe', 'use',
  'var', 'void', 'where', 'while', 'with', 'yield',
]);

const LITERALS = new Set([
  'true', 'false', 'null', 'undefined', 'None', 'True', 'False', 'Some', 'Ok', 'Err', 'NaN',
]);

const PRIMITIVE_TYPES = new Set([
  'str', 'String', 'Vec', 'Option', 'Result', 'Box', 'Arc', 'Rc', 'HashMap', 'HashSet',
  'usize', 'isize', 'u8', 'u16', 'u32', 'u64', 'i8', 'i16', 'i32', 'i64', 'f32', 'f64', 'bool',
  'number', 'string', 'boolean', 'any', 'unknown', 'never', 'Promise', 'Record', 'Array', 'React',
]);

const TOKEN_CLASSES: Record<TokenType, string> = {
  plain: 'text-foreground/90',
  comment: 'text-slate-500 dark:text-slate-400 italic',
  string: 'text-emerald-600 dark:text-emerald-400',
  keyword: 'text-violet-600 dark:text-violet-400 font-medium',
  type: 'text-sky-600 dark:text-sky-400',
  number: 'text-amber-600 dark:text-amber-400',
  func: 'text-indigo-600 dark:text-indigo-300',
};

export function tokenizeLine(line: string, lang: string): Token[] {
  const lowerLang = lang.toLowerCase();
  if (lowerLang === 'text' || lowerLang === 'txt' || lowerLang === 'plain') {
    return [{ type: 'plain', text: line }];
  }

  const tokens: Token[] = [];
  let i = 0;
  const len = line.length;

  while (i < len) {
    // Line comments: // or # (for py/sh/yaml/toml)
    if (
      (line[i] === '/' && line[i + 1] === '/') ||
      (line[i] === '#' && ['py', 'python', 'sh', 'bash', 'shell', 'yml', 'yaml', 'toml', ''].includes(lowerLang))
    ) {
      tokens.push({ type: 'comment', text: line.slice(i) });
      break;
    }

    // Block comment start on same line
    if (line[i] === '/' && line[i + 1] === '*') {
      const end = line.indexOf('*/', i + 2);
      if (end !== -1) {
        tokens.push({ type: 'comment', text: line.slice(i, end + 2) });
        i = end + 2;
        continue;
      }
      tokens.push({ type: 'comment', text: line.slice(i) });
      break;
    }

    // Strings: ", ', `
    const ch = line[i];
    if (ch === '"' || ch === "'" || ch === '`') {
      let j = i + 1;
      while (j < len) {
        if (line[j] === '\\' && j + 1 < len) {
          j += 2;
          continue;
        }
        if (line[j] === ch) {
          j += 1;
          break;
        }
        j += 1;
      }
      tokens.push({ type: 'string', text: line.slice(i, j) });
      i = j;
      continue;
    }

    // Numbers
    if (/[0-9]/.test(ch) && (i === 0 || !/[A-Za-z0-9_]/.test(line[i - 1]))) {
      let j = i;
      while (j < len && /[0-9a-fA-FxXbB._]/.test(line[j])) j += 1;
      tokens.push({ type: 'number', text: line.slice(i, j) });
      i = j;
      continue;
    }

    // Identifiers / keywords / types / function calls
    if (/[A-Za-z_$]/.test(ch)) {
      let j = i;
      while (j < len && /[A-Za-z0-9_$]/.test(line[j])) j += 1;
      const word = line.slice(i, j);
      let type: TokenType = 'plain';
      if (KEYWORDS.has(word)) {
        type = 'keyword';
      } else if (LITERALS.has(word)) {
        type = 'number';
      } else if (PRIMITIVE_TYPES.has(word) || (/^[A-Z][A-Za-z0-9_]*$/.test(word) && word.length > 1)) {
        type = 'type';
      } else if (line[j] === '(') {
        type = 'func';
      }
      tokens.push({ type, text: word });
      i = j;
      continue;
    }

    // Punctuation / whitespace
    let j = i + 1;
    while (j < len && !/[A-Za-z0-9_$"'`/#]/.test(line[j])) j += 1;
    tokens.push({ type: 'plain', text: line.slice(i, j) });
    i = j;
  }

  return tokens;
}

export const CodeBlock: React.FC<CodeBlockProps> = ({
  code,
  language = 'text',
  showLineNumbers = true,
  highlightLine,
  startLine = 1,
  maxHeightClass = 'max-h-[420px]',
}) => {
  const [copied, setCopied] = useState(false);
  const cleanLang = (language || 'text').trim() || 'text';
  const lines = code.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n');

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {}
  };

  return (
    <div className="my-3 overflow-hidden rounded-lg border border-border bg-muted/35 dark:bg-zinc-950/70">
      <div className="flex items-center justify-between gap-2 border-b border-border bg-muted/60 px-3 py-1.5 dark:bg-zinc-900/80">
        <div className="flex items-center gap-1.5 font-mono text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
          <CodeIcon size={11} className="shrink-0" />
          <span>{cleanLang}</span>
          <span className="opacity-50">·</span>
          <span className="normal-case tabular-nums opacity-75">
            {lines.length} {lines.length === 1 ? 'line' : 'lines'}
          </span>
        </div>
        <button
          type="button"
          onClick={handleCopy}
          className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[10.5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground cursor-pointer"
        >
          {copied ? (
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

      <div className={`overflow-auto ${maxHeightClass} py-2.5 font-mono text-[11.5px] leading-[1.6]`}>
        {lines.map((lineText, idx) => {
          const ln = startLine + idx;
          const isHighlighted = highlightLine !== undefined && ln === highlightLine;
          const tokens = tokenizeLine(lineText, cleanLang);
          return (
            <div
              key={idx}
              className={`flex px-3 ${
                isHighlighted
                  ? 'border-l-2 border-primary bg-primary/10'
                  : 'border-l-2 border-transparent hover:bg-muted/40'
              }`}
            >
              {showLineNumbers && (
                <span className="mr-3.5 w-8 shrink-0 select-none text-right text-[10.5px] tabular-nums text-muted-foreground/55">
                  {ln}
                </span>
              )}
              <span className="whitespace-pre text-foreground/90">
                {tokens.length === 0 ? ' ' : tokens.map((tok, tIdx) => (
                  <span key={tIdx} className={TOKEN_CLASSES[tok.type]}>
                    {tok.text}
                  </span>
                ))}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
};
