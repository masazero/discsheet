export function toHalfWidth(str: string): string {
  return (str || '')
    .replace(/[！-～]/g, (ch) => String.fromCharCode(ch.charCodeAt(0) - 0xfee0))
    .replace(/　/g, ' ')
    .replace(/[’‘]/g, "'")
    .replace(/[”“]/g, '"')
    .replace(/～/g, '〜')
    .replace(/\s{2,}/g, ' ')
    .trim();
}

export function cleanFeatNotation(str: string): string {
  return (str || '')
    .replace(/\b(?:featuring|feat|ft)\.?\s+/gi, 'feat. ')
    .replace(/\(\s*feat\.\s*/gi, '(feat. ')
    .replace(/\s{2,}/g, ' ')
    .trim();
}

export function cleanWaveDashAndSpaces(str: string): string {
  return (str || '')
    .replace(/[～~]/g, '〜')
    .replace(/　/g, ' ')
    .replace(/\s{2,}/g, ' ')
    .trim();
}

export function cleanInstrumentalBrackets(str: string): string {
  return (str || '')
    .replace(/[-‐–—]\s*(instrumental|inst\.?|off\s*vocal|karaoke|backing\s*track)\s*[-‐–—]/gi, (_, w: string) => {
      const low = w.toLowerCase();
      if (low.startsWith('off')) return '(Off Vocal)';
      if (low.startsWith('kara')) return '(Karaoke)';
      if (low.startsWith('back')) return '(Backing Track)';
      return '(Instrumental)';
    })
    .replace(/[［\[（(]\s*(instrumental|inst\.?|off\s*vocal|karaoke)\s*[］\]）)]/gi, (_, w: string) => {
      const low = w.toLowerCase();
      if (low.startsWith('off')) return '(Off Vocal)';
      if (low.startsWith('kara')) return '(Karaoke)';
      return '(Instrumental)';
    })
    .replace(/\s{2,}/g, ' ')
    .trim();
}

const SMALL_EN_WORDS = new Set(['a', 'an', 'and', 'as', 'at', 'but', 'by', 'for', 'from', 'in', 'into', 'nor', 'of', 'on', 'or', 'over', 'the', 'to', 'up', 'with']);

export function toTitleCaseEn(str: string): string {
  const tokens = (str || '').split(/(\s+)/);
  let wordIdx = 0;
  return tokens
    .map((tok) => {
      if (!tok || /^\s+$/.test(tok)) return tok;
      // Only transform pure ASCII Latin words (leave Japanese/all-caps acronyms like "DNA" untouched)
      if (/^[A-Za-z][A-Za-z']*$/.test(tok)) {
        const isFirst = wordIdx === 0;
        wordIdx++;
        if (tok.length >= 2 && tok === tok.toUpperCase()) return tok;
        const low = tok.toLowerCase();
        if (!isFirst && SMALL_EN_WORDS.has(low)) return low;
        return low.charAt(0).toUpperCase() + low.slice(1);
      }
      wordIdx++;
      return tok;
    })
    .join('');
}

export function cleanJapaneseCddbAll(str: string): string {
  return cleanInstrumentalBrackets(cleanFeatNotation(cleanWaveDashAndSpaces(toHalfWidth(str))));
}

export function sanitizePathPart(s: string): string {
  return (s || 'Untitled').replace(/[\\/:*?"<>|]/g, '_').replace(/\.+$/, '').trim() || 'Untitled';
}

export function parseDiscNumbers(disc: string): { cur: number; total: number } {
  const parts = (disc || '1/1').split('/');
  const cur = Math.max(1, parseInt((parts[0] || '1').trim(), 10) || 1);
  const total = Math.max(cur, parseInt((parts[1] || String(cur)).trim(), 10) || cur);
  return { cur, total };
}

export function buildFormattedTrackPath(params: {
  baseDir: string;
  pattern: string;
  extension: string;
  albumArtist: string;
  album: string;
  year: string;
  disc: string;
  multiDiscMode: 'subfolder' | 'prefix' | 'normal';
  trackNum: string;
  title: string;
}): string {
  const { cur, total } = parseDiscNumbers(params.disc);
  const isMulti = total > 1 || cur > 1;
  const hasDiscToken = params.pattern.includes('%DISC%') || params.pattern.includes('%DISCNUM%');
  const effectiveTrack =
    isMulti && params.multiDiscMode === 'prefix' && !hasDiscToken
      ? `${cur}-${sanitizePathPart(params.trackNum)}`
      : sanitizePathPart(params.trackNum);

  let rel = params.pattern
    .replace(/%ALBUMARTIST%/g, sanitizePathPart(params.albumArtist))
    .replace(/%ALBUM%/g, sanitizePathPart(params.album))
    .replace(/%YEAR%/g, sanitizePathPart(params.year))
    .replace(/%DISC%/g, `Disc ${cur}`)
    .replace(/%DISCNUM%/g, String(cur))
    .replace(/%TRACK%/g, effectiveTrack)
    .replace(/%TITLE%/g, sanitizePathPart(params.title));

  if (isMulti && params.multiDiscMode === 'subfolder' && !hasDiscToken) {
    const lastSep = Math.max(rel.lastIndexOf('\\'), rel.lastIndexOf('/'));
    if (lastSep >= 0) {
      const sep = rel[lastSep];
      rel = `${rel.slice(0, lastSep)}${sep}Disc ${cur}${sep}${rel.slice(lastSep + 1)}`;
    } else {
      rel = `Disc ${cur}\\${rel}`;
    }
  }

  const base = params.baseDir.replace(/[\\/]+$/, '');
  const ext = params.extension.replace(/^\./, '');
  return `${base}\\${rel}.${ext}`;
}

export function parseDurationSec(str: string): number {
  const [m, s] = (str || '0:00').split(':').map(Number);
  return (m || 0) * 60 + (s || 0);
}

export function formatDuration(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${String(s).padStart(2, '0')}`;
}

export function guessSortKey(input: string): string {
  const clean = toHalfWidth(input);
  return clean.replace(/^(The|A|An)\s+/i, '').trim();
}
