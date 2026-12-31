import type { EncoderPreset } from '../types';

export type TagFamily =
  | 'vorbis'
  | 'id3v23'
  | 'id3v24'
  | 'id3v1'
  | 'mp4'
  | 'apev2'
  | 'riff'
  | 'unknown';

export type CompatLevel = 'native' | 'extended' | 'unsupported';

export interface FieldCompat {
  level: CompatLevel;
  symbol: '◎' | '△' | '✕';
  shortLabel: string;
  frame: string;
  note: string;
}

export interface TagFamilyMeta {
  family: TagFamily;
  label: string;
  shortLabel: string;
  encoding: string;
  summary: string;
}

export const TAG_FAMILY_INFO: Record<TagFamily, TagFamilyMeta> = {
  vorbis: {
    family: 'vorbis',
    label: 'Vorbis Comment (UTF-8)',
    shortLabel: 'Vorbis Comment',
    encoding: 'UTF-8',
    summary: 'FLAC / Ogg / Opus 標準。全拡張タグ・Sortタグ・歌詞に柔軟に対応',
  },
  id3v23: {
    family: 'id3v23',
    label: 'ID3v2.3 (UTF-16 · 標準)',
    shortLabel: 'ID3v2.3',
    encoding: 'UTF-16',
    summary: 'Windows・Walkman・カーナビ等で最も互換性が高い標準形式（一部Sort/拡張項目はiTunes/TXXX拡張フレーム）',
  },
  id3v24: {
    family: 'id3v24',
    label: 'ID3v2.4 (UTF-8)',
    shortLabel: 'ID3v2.4',
    encoding: 'UTF-8',
    summary: 'Sortタグ(TSOT/TSOP/TSOA)や編曲(TIPL)が正式標準化された新規格（一部旧機器は非対応）',
  },
  id3v1: {
    family: 'id3v1',
    label: 'ID3v1 (旧規格 · 制限あり)',
    shortLabel: 'ID3v1',
    encoding: '30バイト制限',
    summary: '基本6項目のみ対応の旧規格。保存時にID3v2.3へアップグレードすることを推奨',
  },
  mp4: {
    family: 'mp4',
    label: 'MP4 Atom (iTunes · UTF-8)',
    shortLabel: 'MP4 Atom',
    encoding: 'UTF-8',
    summary: 'M4A (ALAC/AAC) の iTunes 標準タグ。Sortタグや歌詞を含め幅広く対応',
  },
  apev2: {
    family: 'apev2',
    label: 'APEv2 (UTF-8)',
    shortLabel: 'APEv2',
    encoding: 'UTF-8',
    summary: 'WavPack / Monkey\'s Audio 標準。任意のキーを UTF-8 で格納可能',
  },
  riff: {
    family: 'riff',
    label: 'RIFF INFO (WAV旧規格)',
    shortLabel: 'RIFF INFO',
    encoding: '基本項目のみ',
    summary: 'WAV の簡易ヘッダ。DiscSheet は ID3v2 チャンクも併用して拡張タグを保持します',
  },
  unknown: {
    family: 'unknown',
    label: 'タグ未検出 / 汎用',
    shortLabel: '未検出',
    encoding: 'UTF-8',
    summary: 'ファイルにタグが存在しません（保存時にフォーマット標準タグを作成します）',
  },
};

export function resolveTagFamilyForExtension(
  extRaw: string,
  id3Setting: 'id3v23' | 'id3v24' | 'keep' = 'id3v23'
): TagFamily {
  const ext = (extRaw || '').toLowerCase().replace(/^\./, '');
  if (ext === 'flac' || ext === 'ogg' || ext === 'opus') return 'vorbis';
  if (ext === 'm4a' || ext === 'mp4' || ext === 'aac') return 'mp4';
  if (ext === 'wv' || ext === 'ape' || ext === 'mpc') return 'apev2';
  if (ext === 'mp3' || ext === 'wav' || ext === 'aiff' || ext === 'aif') {
    return id3Setting === 'id3v24' ? 'id3v24' : 'id3v23';
  }
  return 'vorbis';
}

export function detectTagFamilyFromFormat(tagFormat: string | undefined, filePath?: string): TagFamily {
  const fmt = (tagFormat || '').toLowerCase();
  if (fmt.includes('vorbis')) return 'vorbis';
  if (fmt.includes('id3v2.4')) return 'id3v24';
  if (fmt.includes('id3v2.3') || fmt.includes('id3v2.2') || fmt.includes('id3v2')) return 'id3v23';
  if (fmt.includes('mp4')) return 'mp4';
  if (fmt.includes('ape')) return 'apev2';
  if (fmt.includes('id3v1')) return 'id3v1';
  if (fmt.includes('riff')) return 'riff';
  if (filePath) {
    const ext = filePath.split('.').pop() || '';
    return resolveTagFamilyForExtension(ext, 'id3v23');
  }
  return 'unknown';
}

export function describeCdAudioSpec(codec: EncoderPreset | undefined): string {
  const ext = (codec?.extension || 'flac').toLowerCase();
  const name = codec?.name || 'FLAC 1.5 (-8 最高圧縮)';
  if (ext === 'flac') return `${name} · 44.1kHz / 16bit · Stereo (2ch) · Lossless`;
  if (ext === 'wav') return `WAV (PCM 無圧縮) · 44.1kHz / 16bit · Stereo (2ch) · 1411 kbps`;
  if (ext === 'm4a') {
    return codec?.lossless
      ? `ALAC (M4A) · 44.1kHz / 16bit · Stereo (2ch) · Lossless`
      : `AAC (M4A) · 44.1kHz · Stereo (2ch)`;
  }
  if (ext === 'mp3') return `${name} · 44.1kHz · Stereo (2ch)`;
  if (ext === 'opus') return `${name} · 48.0kHz · Stereo (2ch)`;
  if (ext === 'wv' || ext === 'ape') return `${name} · 44.1kHz / 16bit · Stereo (2ch) · Lossless`;
  return `${name} · 44.1kHz / 16bit · Stereo (2ch)`;
}

type MatrixEntry = [CompatLevel, string, string];

const COMPAT_MATRIX: Record<string, Partial<Record<TagFamily, MatrixEntry>>> = {
  num: {
    vorbis: ['native', 'TRACKNUMBER', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TRCK', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'TRCK', 'ID3v2.4 標準フレーム'],
    id3v1: ['native', 'ID3v1.1 Track', 'ID3v1.1 標準（1〜255の数値のみ）'],
    mp4: ['native', 'trkn', 'MP4 標準 Atom'],
    apev2: ['native', 'Track', 'APEv2 標準キー'],
    riff: ['native', 'ITRK', 'RIFF INFO 標準チャンク'],
  },
  title: {
    vorbis: ['native', 'TITLE', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TIT2', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'TIT2', 'ID3v2.4 標準フレーム'],
    id3v1: ['native', 'ID3v1 Title', 'ID3v1 標準（30バイト制限）'],
    mp4: ['native', '©nam', 'MP4 標準 Atom'],
    apev2: ['native', 'Title', 'APEv2 標準キー'],
    riff: ['native', 'INAM', 'RIFF INFO 標準チャンク'],
  },
  artist: {
    vorbis: ['native', 'ARTIST', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TPE1', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'TPE1', 'ID3v2.4 標準フレーム'],
    id3v1: ['native', 'ID3v1 Artist', 'ID3v1 標準（30バイト制限）'],
    mp4: ['native', '©ART', 'MP4 標準 Atom'],
    apev2: ['native', 'Artist', 'APEv2 標準キー'],
    riff: ['native', 'IART', 'RIFF INFO 標準チャンク'],
  },
  composer: {
    vorbis: ['native', 'COMPOSER', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TCOM', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'TCOM', 'ID3v2.4 標準フレーム'],
    id3v1: ['unsupported', '非対応', 'ID3v1 には作曲者フィールドがありません'],
    mp4: ['native', '©wrt', 'MP4 標準 Atom'],
    apev2: ['native', 'Composer', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非標準（WAV の ID3v2 チャンクへ保存）'],
  },
  titleSort: {
    vorbis: ['native', 'TITLESORT', 'Vorbis Comment 標準ソートキー（iTunes / MusicBee / foobar2000 対応）'],
    id3v23: ['extended', 'TSOT (iTunes拡張)', 'ID3v2.3 では iTunes 拡張フレームとして保存（主要プレイヤー対応）'],
    id3v24: ['native', 'TSOT', 'ID3v2.4 正式標準フレーム（Track Title Sort）'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は Sort(読み) タグ非対応です'],
    mp4: ['native', 'sonm', 'MP4 (iTunes) 標準 Sort Atom'],
    apev2: ['extended', 'TITLESORT', 'APEv2 拡張キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（WAV の ID3v2 チャンクへ保存）'],
  },
  album: {
    vorbis: ['native', 'ALBUM', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TALB', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'TALB', 'ID3v2.4 標準フレーム'],
    id3v1: ['native', 'ID3v1 Album', 'ID3v1 標準（30バイト制限）'],
    mp4: ['native', '©alb', 'MP4 標準 Atom'],
    apev2: ['native', 'Album', 'APEv2 標準キー'],
    riff: ['native', 'IPRD', 'RIFF INFO 標準チャンク'],
  },
  albumArtist: {
    vorbis: ['native', 'ALBUMARTIST', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TPE2', 'ID3v2.3 標準フレーム（Album Artist）'],
    id3v24: ['native', 'TPE2', 'ID3v2.4 標準フレーム（Album Artist）'],
    id3v1: ['unsupported', '非対応', 'ID3v1 にはアルバムアーティスト項目がありません'],
    mp4: ['native', 'aART', 'MP4 標準 Atom'],
    apev2: ['native', 'Album Artist', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非標準（ID3v2 併用）'],
  },
  year: {
    vorbis: ['native', 'DATE', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TYER', 'ID3v2.3 標準フレーム（年）'],
    id3v24: ['native', 'TDRC', 'ID3v2.4 標準フレーム（録音日時）'],
    id3v1: ['native', 'ID3v1 Year', 'ID3v1 標準（4桁年のみ）'],
    mp4: ['native', '©day', 'MP4 標準 Atom'],
    apev2: ['native', 'Year', 'APEv2 標準キー'],
    riff: ['native', 'ICRD', 'RIFF INFO 標準チャンク'],
  },
  genre: {
    vorbis: ['native', 'GENRE', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TCON', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'TCON', 'ID3v2.4 標準フレーム'],
    id3v1: ['extended', 'ID3v1 Genre ID', 'ID3v1 は定義済みジャンル番号のみ対応'],
    mp4: ['native', '©gen', 'MP4 標準 Atom'],
    apev2: ['native', 'Genre', 'APEv2 標準キー'],
    riff: ['native', 'IGNR', 'RIFF INFO 標準チャンク'],
  },
  disc: {
    vorbis: ['native', 'DISCNUMBER / DISCTOTAL', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TPOS', 'ID3v2.3 標準フレーム（Part of a set）'],
    id3v24: ['native', 'TPOS', 'ID3v2.4 標準フレーム'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は Disc 番号非対応です'],
    mp4: ['native', 'disk', 'MP4 標準 Atom'],
    apev2: ['native', 'Disc', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  catalog: {
    vorbis: ['native', 'CATALOGNUMBER', 'Vorbis Comment 慣用標準キー'],
    id3v23: ['extended', 'TXXX:CATALOGNUMBER', 'ID3v2.3 ユーザー定義フレーム (TXXX) として保存'],
    id3v24: ['extended', 'TXXX:CATALOGNUMBER', 'ID3v2.4 ユーザー定義フレーム (TXXX) として保存'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は規格品番非対応です'],
    mp4: ['extended', '----:CATALOGNUMBER', 'MP4 フリーフォーム Atom (----) として保存'],
    apev2: ['native', 'CatalogNumber', 'APEv2 キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  comment: {
    vorbis: ['native', 'COMMENT', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'COMM', 'ID3v2.3 標準フレーム'],
    id3v24: ['native', 'COMM', 'ID3v2.4 標準フレーム'],
    id3v1: ['native', 'ID3v1 Comment', 'ID3v1 標準（28バイト制限）'],
    mp4: ['native', '©cmt', 'MP4 標準 Atom'],
    apev2: ['native', 'Comment', 'APEv2 標準キー'],
    riff: ['native', 'ICMT', 'RIFF INFO 標準チャンク'],
  },
  publisher: {
    vorbis: ['native', 'LABEL / PUBLISHER', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TPUB', 'ID3v2.3 標準フレーム（Publisher / レーベル）'],
    id3v24: ['native', 'TPUB', 'ID3v2.4 標準フレーム'],
    id3v1: ['unsupported', '非対応', 'ID3v1 はレーベル非対応です'],
    mp4: ['extended', '----:LABEL', 'MP4 フリーフォーム Atom (----) として保存'],
    apev2: ['native', 'Label', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  bpm: {
    vorbis: ['native', 'BPM', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TBPM', 'ID3v2.3 標準フレーム（整数推奨）'],
    id3v24: ['native', 'TBPM', 'ID3v2.4 標準フレーム'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は BPM 非対応です'],
    mp4: ['native', 'tmpo', 'MP4 標準 Atom（整数 BPM）'],
    apev2: ['native', 'BPM', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  lyricist: {
    vorbis: ['native', 'LYRICIST', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TEXT', 'ID3v2.3 標準フレーム（Lyricist / 作詞）'],
    id3v24: ['native', 'TEXT', 'ID3v2.4 標準フレーム'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は作詞者非対応です'],
    mp4: ['extended', '----:LYRICIST', 'MP4 フリーフォーム Atom (----) として保存'],
    apev2: ['native', 'Lyricist', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  arranger: {
    vorbis: ['native', 'ARRANGER', 'Vorbis Comment 標準キー'],
    id3v23: ['extended', 'IPLS / TXXX:ARRANGER', 'ID3v2.3 拡張フレームとして保存'],
    id3v24: ['extended', 'TIPL / TXXX:ARRANGER', 'ID3v2.4 関与者フレーム (TIPL) または TXXX として保存'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は編曲者非対応です'],
    mp4: ['extended', '----:ARRANGER', 'MP4 フリーフォーム Atom (----) として保存'],
    apev2: ['native', 'Arranger', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  grouping: {
    vorbis: ['native', 'GROUPING', 'Vorbis Comment 標準キー'],
    id3v23: ['native', 'TIT1', 'ID3v2.3 標準フレーム（Content Group）'],
    id3v24: ['native', 'TIT1', 'ID3v2.4 標準フレーム'],
    id3v1: ['unsupported', '非対応', 'ID3v1 はグループ非対応です'],
    mp4: ['native', '©grp', 'MP4 標準 Atom'],
    apev2: ['native', 'Grouping', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
  lyrics: {
    vorbis: ['native', 'LYRICS', 'Vorbis Comment 標準キー（UTF-8 全文対応）'],
    id3v23: ['native', 'USLT', 'ID3v2.3 標準フレーム（非同期歌詞）'],
    id3v24: ['native', 'USLT', 'ID3v2.4 標準フレーム（非同期歌詞）'],
    id3v1: ['unsupported', '非対応', 'ID3v1 は歌詞非対応です'],
    mp4: ['native', '©lyr', 'MP4 標準 Atom'],
    apev2: ['native', 'Lyrics', 'APEv2 標準キー'],
    riff: ['unsupported', '非対応 (ID3併用)', 'RIFF INFO 非対応（ID3v2 併用）'],
  },
};

export function getFieldCompat(fieldKey: string, family: TagFamily): FieldCompat | null {
  if (fieldKey === 'filename' || fieldKey === 'tagFormat') return null;
  const row = COMPAT_MATRIX[fieldKey];
  if (!row) return null;
  const entry = row[family] || row.vorbis;
  if (!entry) return null;
  const [level, frame, note] = entry;
  return {
    level,
    symbol: level === 'native' ? '◎' : level === 'extended' ? '△' : '✕',
    shortLabel: level === 'native' ? '標準' : level === 'extended' ? '拡張' : '非対応',
    frame,
    note,
  };
}
