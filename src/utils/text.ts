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

export function sanitizePathPart(s: string): string {
  return (s || 'Untitled').replace(/[\\/:*?"<>|]/g, '_').trim();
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
