import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  applyReplayGainFlac,
  audioFileToSrc,
  autoFetchCover,
  calibrateDriveOffset,
  cancelCdRip,
  checkDriveMediaState,
  checkExistingRipFiles,
  checkForUpdates,
  clearRipHistory,
  deleteRipHistoryEntry,
  downloadAndInstallUpdate,
  ejectOpticalDrive,
  fetchCoverResized,
  fetchLyricsBatch,
  generateSortReadings,
  getAppVersion,
  getCdStreamUrl,
  getDefaultMusicDir,
  getEncodersDir,
  getExplorerMenuStatus,
  getStartupOpenPaths,
  getUpdaterConfig,
  inspectOpticalDisc,
  listEncoders,
  listOpticalDrives,
  loadAppSettings,
  loadRipHistory,
  lookupCdMetadata,
  onRipProgress,
  onUpdateProgress,
  onWindowFileDrop,
  openExternalUrl,
  openFolderInExplorer,
  organizeFilesByTags,
  pickFolderDialog,
  readCdToc,
  resizeCoverDataUrl,
  saveAppSettings,
  saveSteTracks,
  saveUpdaterToken,
  scanDroppedPaths,
  scanMusicFolder,
  searchAlbumCovers,
  searchCdMetadata,
  searchWebCovers,
  setExplorerMenuEnabled as setExplorerMenuEnabledApi,
  startCdRip,
  verifyAudioFiles,
} from './api';
import type {
  AlbumMeta,
  CdTocInfo,
  CdTrackRow,
  CoverCandidate,
  DiscInspectionResult,
  DriveInfo,
  EncoderPreset,
  LyricsQueryItem,
  MetadataCandidate,
  OffsetCalibrationResult,
  RipHistoryEntry,
  SortReadingItem,
  SteSaveItem,
  SteTrack,
  UpdateCheckResult,
  UpdateProgressEvent,
  UpdaterConfigStatus,
} from './types';
import {
  buildFormattedTrackPath,
  cleanFeatNotation,
  cleanInstrumentalBrackets,
  cleanJapaneseCddbAll,
  cleanWaveDashAndSpaces,
  formatDuration,
  guessSortKey,
  parseDiscNumbers,
  parseDurationSec,
  sanitizePathPart,
  toHalfWidth,
  toTitleCaseEn,
} from './utils/text';
import {
  describeCdAudioSpec,
  detectTagFamilyFromFormat,
  getFieldCompat,
  resolveTagFamilyForExtension,
  TAG_FAMILY_INFO,
} from './utils/tagCompat';

type Mode = 'cd' | 'ste';
type ColKey =
  | 'num'
  | 'title'
  | 'artist'
  | 'composer'
  | 'titleSort'
  | 'filename'
  | 'tagFormat'
  | 'album'
  | 'albumArtist'
  | 'year'
  | 'genre'
  | 'disc'
  | 'catalog'
  | 'comment'
  | 'publisher'
  | 'bpm'
  | 'lyricist'
  | 'arranger'
  | 'grouping'
  | 'lyrics';

type OptionalColKey = Exclude<ColKey, 'num' | 'title' | 'artist'>;

interface GridCol {
  key: ColKey;
  label: string;
  letter: string;
  width: string;
  mono?: boolean;
  align?: 'center' | 'left';
  readOnly?: boolean;
}

interface OptionalColDef {
  key: OptionalColKey;
  label: string;
  width: string;
  mono?: boolean;
  align?: 'center' | 'left';
  steOnly?: boolean;
  readOnly?: boolean;
  group: 'basic' | 'album' | 'detail';
}

const OPTIONAL_COL_DEFS: OptionalColDef[] = [
  { key: 'album', label: 'アルバム', width: '160px', steOnly: true, group: 'album' },
  { key: 'albumArtist', label: 'アルバムアーティスト', width: '150px', steOnly: true, group: 'album' },
  { key: 'year', label: '発売年', width: '68px', mono: true, align: 'center', steOnly: true, group: 'album' },
  { key: 'genre', label: 'ジャンル', width: '110px', steOnly: true, group: 'album' },
  { key: 'disc', label: 'Disc', width: '64px', mono: true, align: 'center', steOnly: true, group: 'album' },
  { key: 'composer', label: '作曲', width: '130px', group: 'basic' },
  { key: 'lyricist', label: '作詞', width: '120px', group: 'detail' },
  { key: 'arranger', label: '編曲', width: '120px', group: 'detail' },
  { key: 'titleSort', label: 'Sort(読み)', width: '140px', group: 'basic' },
  { key: 'publisher', label: 'レーベル', width: '130px', group: 'detail' },
  { key: 'comment', label: 'コメント', width: '160px', group: 'detail' },
  { key: 'bpm', label: 'BPM', width: '64px', mono: true, align: 'center', group: 'detail' },
  { key: 'grouping', label: 'グループ', width: '120px', group: 'detail' },
  { key: 'lyrics', label: '歌詞', width: '180px', group: 'detail' },
  { key: 'catalog', label: '規格品番', width: '108px', mono: true, steOnly: true, group: 'album' },
  { key: 'filename', label: 'ファイル名', width: '210px', mono: true, steOnly: true, group: 'basic' },
  { key: 'tagFormat', label: 'タグ形式', width: '124px', mono: true, readOnly: true, group: 'basic' },
];

// All ID3v2.3 standard frames (◎) + Sort(読み) + 編曲 are visible by default in both CD & STE modes!
const VISIBLE_COLS_SCHEMA_VERSION = 2;

const DEFAULT_VISIBLE_COLS: Record<OptionalColKey, boolean> = {
  album: true,
  albumArtist: true,
  year: true,
  genre: true,
  disc: true,
  composer: true,
  lyricist: true,
  arranger: true,
  titleSort: true,
  publisher: true,
  comment: true,
  bpm: true,
  grouping: true,
  lyrics: true,
  catalog: false,
  filename: true,
  tagFormat: true,
};

const COMPACT_VISIBLE_COLS: Record<OptionalColKey, boolean> = {
  album: false,
  albumArtist: false,
  year: false,
  genre: false,
  disc: false,
  composer: true,
  lyricist: false,
  arranger: false,
  titleSort: true,
  publisher: false,
  comment: false,
  bpm: false,
  grouping: false,
  lyrics: false,
  catalog: false,
  filename: true,
  tagFormat: true,
};

function colIndexToLetter(idx: number): string {
  let n = idx;
  let res = '';
  while (n >= 0) {
    res = String.fromCharCode((n % 26) + 65) + res;
    n = Math.floor(n / 26) - 1;
  }
  return res;
}

interface Snapshot {
  cdAlbum: AlbumMeta;
  cdTracks: CdTrackRow[];
  steTracks: SteTrack[];
}

const STE_DIFF_KEYS: (keyof SteTrack)[] = [
  'num',
  'title',
  'artist',
  'composer',
  'titleSort',
  'filename',
  'album',
  'albumArtist',
  'artistSort',
  'albumSort',
  'year',
  'genre',
  'disc',
  'catalog',
  'comment',
  'publisher',
  'bpm',
  'lyricist',
  'arranger',
  'grouping',
  'lyrics',
];

const CD_DIFF_KEYS: (keyof CdTrackRow)[] = [
  'num',
  'title',
  'artist',
  'composer',
  'titleSort',
  'comment',
  'publisher',
  'bpm',
  'lyricist',
  'arranger',
  'grouping',
  'lyrics',
];

const EMPTY_ALBUM: AlbumMeta = {
  album: '',
  albumArtist: '',
  artistSort: '',
  albumSort: '',
  year: '',
  genre: '',
  disc: '1/1',
  catalog: '',
};

function readCachedSettingsSync(): Record<string, unknown> {
  try {
    const raw = window.localStorage.getItem('discsheet_settings_v1');
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object') return parsed as Record<string, unknown>;
    }
  } catch {
    // ignore
  }
  return {};
}

function mergeVisibleCols(raw: unknown, schemaVersion?: unknown): Record<OptionalColKey, boolean> {
  const merged: Record<OptionalColKey, boolean> = { ...DEFAULT_VISIBLE_COLS };
  if (raw && typeof raw === 'object') {
    const obj = raw as Record<string, unknown>;
    const isUpgradingFromLegacy = schemaVersion !== VISIBLE_COLS_SCHEMA_VERSION;
    (Object.keys(DEFAULT_VISIBLE_COLS) as OptionalColKey[]).forEach((k) => {
      if (typeof obj[k] === 'boolean') {
        // When upgrading from v0.7.2 or earlier, automatically turn ON all ID3v2.3 standard columns
        // while keeping any extra columns the user previously enabled; after v2 is saved, respect exact toggles!
        merged[k] = isUpgradingFromLegacy ? DEFAULT_VISIBLE_COLS[k] || (obj[k] as boolean) : (obj[k] as boolean);
      }
    });
  }
  return merged;
}

export default function App() {
  const [initCfg] = useState<Record<string, unknown>>(() => readCachedSettingsSync());
  const settingsLoadedRef = useRef(false);

  const [theme, setTheme] = useState<'dark' | 'light'>(
    initCfg.theme === 'light' ? 'light' : 'dark'
  );
  const [mode, setMode] = useState<Mode>('cd');

  // Optical Drives & CD state
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [selectedDrive, setSelectedDrive] = useState<string>('');
  const [toc, setToc] = useState<CdTocInfo | null>(null);
  const [dbCandidates, setDbCandidates] = useState<MetadataCandidate[]>([]);
  const [activeCandIdx, setActiveCandIdx] = useState<number>(0);
  const [cdPhase, setCdPhase] = useState<
    'detecting_drives' | 'reading_toc' | 'looking_up_cddb' | 'matched' | 'not_found' | 'no_disc' | 'error'
  >('detecting_drives');
  const cdLoading = cdPhase === 'detecting_drives' || cdPhase === 'reading_toc' || cdPhase === 'looking_up_cddb';

  const [cdAlbum, setCdAlbum] = useState<AlbumMeta>(EMPTY_ALBUM);
  const [cdTracks, setCdTracks] = useState<CdTrackRow[]>([]);
  const [cdBaseline, setCdBaseline] = useState<CdTrackRow[]>([]);
  const [cdCoverUrl, setCdCoverUrl] = useState<string | null>(null);
  const [cdCoverMeta, setCdCoverMeta] = useState<string>('待機中');
  const [coverFetching, setCoverFetching] = useState(false);

  // STE (Folder Tag Editor) state
  const [steFolder, setSteFolder] = useState<string>('');
  const [steTracks, setSteTracks] = useState<SteTrack[]>([]);
  const [steBaseline, setSteBaseline] = useState<SteTrack[]>([]);
  const [steSearch, setSteSearch] = useState<string>('');
  const [steSaving, setSteSaving] = useState(false);
  const [steVerifying, setSteVerifying] = useState(false);
  const [steId3Version, setSteId3Version] = useState<'id3v23' | 'id3v24' | 'keep'>(
    initCfg.steId3Version === 'id3v24' || initCfg.steId3Version === 'keep' ? initCfg.steId3Version : 'id3v23'
  );

  // Encoders & Settings (auto-persisted to %APPDATA%\DiscSheet\settings.json & localStorage)
  const [encoders, setEncoders] = useState<EncoderPreset[]>([]);
  const [encodersDir, setEncodersDir] = useState<string>('');
  const [codecId, setCodecId] = useState<string>(
    typeof initCfg.codecId === 'string' && initCfg.codecId ? initCfg.codecId : 'flac'
  );
  const [threads, setThreads] = useState<number>(
    typeof initCfg.threads === 'number' && initCfg.threads > 0 ? initCfg.threads : 8
  );
  const [outputBaseDir, setOutputBaseDir] = useState<string>(
    typeof initCfg.outputBaseDir === 'string' && initCfg.outputBaseDir ? initCfg.outputBaseDir : 'C:\\Users\\Music\\FLAC'
  );
  const [pathPattern, setPathPattern] = useState<string>(
    typeof initCfg.pathPattern === 'string' && initCfg.pathPattern
      ? initCfg.pathPattern
      : '%ALBUMARTIST%\\%ALBUM%\\%TRACK% - %TITLE%'
  );
  const [optAccurateRip, setOptAccurateRip] = useState<boolean>(
    typeof initCfg.optAccurateRip === 'boolean' ? initCfg.optAccurateRip : true
  );
  const [optAutoEject, setOptAutoEject] = useState<boolean>(
    typeof initCfg.optAutoEject === 'boolean' ? initCfg.optAutoEject : true
  );
  const [optWriteCue, setOptWriteCue] = useState<boolean>(
    typeof initCfg.optWriteCue === 'boolean' ? initCfg.optWriteCue : true
  );
  const [optFolderJpg, setOptFolderJpg] = useState<boolean>(
    typeof initCfg.optFolderJpg === 'boolean' ? initCfg.optFolderJpg : true
  );
  const [optCoverMaxDim, setOptCoverMaxDim] = useState<number>(
    typeof initCfg.optCoverMaxDim === 'number' ? initCfg.optCoverMaxDim : 1000
  );
  const [optExistingPolicy, setOptExistingPolicy] = useState<'skip' | 'overwrite'>(
    initCfg.optExistingPolicy === 'overwrite' ? 'overwrite' : 'skip'
  );
  const [optReadOffsetOverride, setOptReadOffsetOverride] = useState<string>(
    typeof initCfg.optReadOffsetOverride === 'string' ? initCfg.optReadOffsetOverride : ''
  );
  const [driveOffsets, setDriveOffsets] = useState<Record<string, number>>(() => {
    const raw = initCfg.driveOffsets;
    if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
      const out: Record<string, number> = {};
      for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
        if (typeof v === 'number' && Number.isFinite(v)) out[k] = Math.trunc(v);
      }
      return out;
    }
    return {};
  });
  const [calibratingOffset, setCalibratingOffset] = useState<boolean>(false);
  const [calibrationResult, setCalibrationResult] = useState<OffsetCalibrationResult | null>(null);
  const [optSortScript, setOptSortScript] = useState<'hiragana' | 'katakana'>(
    initCfg.optSortScript === 'katakana' ? 'katakana' : 'hiragana'
  );
  const [optSortUseWiki, setOptSortUseWiki] = useState<boolean>(
    typeof initCfg.optSortUseWiki === 'boolean' ? initCfg.optSortUseWiki : true
  );
  // ReplayGain defaults strictly to FALSE (OFF) to leave audio untouched unless explicitly opted in
  const [optReplayGain, setOptReplayGain] = useState<boolean>(
    typeof initCfg.optReplayGain === 'boolean' ? initCfg.optReplayGain : false
  );
  const [optAutoDetectCd, setOptAutoDetectCd] = useState<boolean>(
    typeof initCfg.optAutoDetectCd === 'boolean' ? initCfg.optAutoDetectCd : true
  );
  const [optMultiDiscMode, setOptMultiDiscMode] = useState<'subfolder' | 'prefix' | 'normal'>(
    initCfg.optMultiDiscMode === 'prefix' || initCfg.optMultiDiscMode === 'normal'
      ? initCfg.optMultiDiscMode
      : 'subfolder'
  );
  const [optLyricsSynced, setOptLyricsSynced] = useState<boolean>(
    typeof initCfg.optLyricsSynced === 'boolean' ? initCfg.optLyricsSynced : false
  );
  const [explorerMenuEnabled, setExplorerMenuEnabled] = useState<boolean>(false);
  const [sortGenerating, setSortGenerating] = useState<boolean>(false);
  const [lyricsFetching, setLyricsFetching] = useState<boolean>(false);
  const [steApplyingRg, setSteApplyingRg] = useState<boolean>(false);
  const [dragOverWindow, setDragOverWindow] = useState<boolean>(false);
  const [cleanMenuOpen, setCleanMenuOpen] = useState<boolean>(false);
  const [pendingMultiDisc, setPendingMultiDisc] = useState<{
    nextDisc: number;
    totalDiscs: number;
    album: string;
    albumArtist: string;
    artistSort: string;
    albumSort: string;
    year: string;
    genre: string;
    catalog: string;
    coverUrl: string | null;
    coverMeta: string;
  } | null>(null);
  const pendingMultiDiscRef = useRef(pendingMultiDisc);
  pendingMultiDiscRef.current = pendingMultiDisc;

  // Column visibility picker (persisted!)
  const [visibleCols, setVisibleCols] = useState<Record<OptionalColKey, boolean>>(() =>
    mergeVisibleCols(initCfg.visibleCols, initCfg.visibleColsVersion)
  );
  const [colMenuOpen, setColMenuOpen] = useState(false);

  // Spreadsheet selection & editing
  const [active, setActive] = useState({ r: 0, c: 1 });
  const [anchor, setAnchor] = useState({ r: 0, c: 1 });
  const [isSelecting, setIsSelecting] = useState(false);
  const [editing, setEditing] = useState<{ r: number; c: number; original: string; value: string } | null>(null);
  const [fillDrag, setFillDrag] = useState<{ startR: number; endR: number; col: number } | null>(null);
  const [undoStack, setUndoStack] = useState<Snapshot[]>([]);
  const [redoStack, setRedoStack] = useState<Snapshot[]>([]);

  // Replace bar
  const [replaceOpen, setReplaceOpen] = useState(false);
  const [findText, setFindText] = useState('');
  const [replaceText, setReplaceText] = useState('');
  const [replaceScope, setReplaceScope] = useState<'all' | ColKey>('all');

  // Ripping state + post-eject result retention + persistent rip history
  const [ripping, setRipping] = useState(false);
  const [lastLogText, setLastLogText] = useState('');
  const [lastOutputDir, setLastOutputDir] = useState('');
  const [statusMsg, setStatusMsg] = useState('');
  const [cdEjectedWithResults, setCdEjectedWithResults] = useState(false);
  const cdHasRipResultsRef = useRef(false);
  const [ripHistory, setRipHistory] = useState<RipHistoryEntry[]>([]);
  const [selectedHistoryId, setSelectedHistoryId] = useState<string | null>(null);
  const [historyViewTab, setHistoryViewTab] = useState<'tracks' | 'log'>('tracks');

  // Modals & Drawers
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [driveModalOpen, setDriveModalOpen] = useState(false);
  const [discInspectorOpen, setDiscInspectorOpen] = useState(false);
  const [discInspectLoading, setDiscInspectLoading] = useState(false);
  const [discInspectError, setDiscInspectError] = useState('');
  const [discInspectData, setDiscInspectData] = useState<DiscInspectionResult | null>(null);
  const [nonAudioMedia, setNonAudioMedia] = useState<{
    profile: string;
    category: string;
    label: string;
    volumeLabel: string;
    explanation?: string;
  } | null>(null);
  const lastNonAudioMediaKeyRef = useRef('');
  const [logModalOpen, setLogModalOpen] = useState(false);
  const [searchModalOpen, setSearchModalOpen] = useState(false);
  const [manualQuery, setManualQuery] = useState('');
  const [manualResults, setManualResults] = useState<MetadataCandidate[]>([]);
  const [manualLoading, setManualLoading] = useState(false);

  const [coverModalOpen, setCoverModalOpen] = useState(false);
  const [coverModalTab, setCoverModalTab] = useState<'web' | 'db'>('web');
  const [coverQuery, setCoverQuery] = useState('');
  const [coverDirectUrl, setCoverDirectUrl] = useState('');
  const [coverCandidates, setCoverCandidates] = useState<CoverCandidate[]>([]);
  const [coverLoading, setCoverLoading] = useState(false);
  const [coverApplying, setCoverApplying] = useState(false);

  const [fnModalOpen, setFnModalOpen] = useState(false);
  const [fnDir, setFnDir] = useState<'to-file' | 'to-tag'>('to-file');
  const [fnFormat, setFnFormat] = useState('%TRACK% - %TITLE%');

  const [organizeModalOpen, setOrganizeModalOpen] = useState(false);
  const [organizeBaseDir, setOrganizeBaseDir] = useState('');
  const [organizePattern, setOrganizePattern] = useState('%ALBUMARTIST%\\%ALBUM%\\%TRACK% - %TITLE%');
  const [organizeMoveSidecars, setOrganizeMoveSidecars] = useState(true);
  const [organizeRemoveEmpty, setOrganizeRemoveEmpty] = useState(true);
  const [organizing, setOrganizing] = useState(false);

  // Software Version & Auto-Updater state
  const [appVersion, setAppVersion] = useState<string>('0.7.5');
  const [updaterConfig, setUpdaterConfig] = useState<UpdaterConfigStatus>({
    hasToken: false,
    repo: 'masazero/discsheet',
  });
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [githubTokenInput, setGithubTokenInput] = useState('');

  // Audition audio player (real HTML5 audio for local files + real-time CD HTTP streaming)
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [playingTrack, setPlayingTrack] = useState<{
    id: string;
    title: string;
    artist: string;
    source: 'local' | 'cd';
    sourceLabel: string;
  } | null>(null);
  const [previewLoadingId, setPreviewLoadingId] = useState<string | null>(null);
  const [playAutoNext, setPlayAutoNext] = useState(true);
  const [isPaused, setIsPaused] = useState(false);
  const [playCur, setPlayCur] = useState(0);
  const [playDur, setPlayDur] = useState(0);
  const [playVol, setPlayVol] = useState(0.5);

  // Toast
  const [toast, setToast] = useState<{ msg: string; tone: 'laser' | 'accurate' | 'retry' | 'fault'; visible: boolean }>({
    msg: '',
    tone: 'laser',
    visible: false,
  });
  const toastTimerRef = useRef<number | null>(null);
  const gridWrapRef = useRef<HTMLDivElement | null>(null);
  const coverInputRef = useRef<HTMLInputElement | null>(null);

  const showToast = useCallback((msg: string, tone: 'laser' | 'accurate' | 'retry' | 'fault' = 'laser') => {
    setToast({ msg, tone, visible: true });
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => {
      setToast((prev) => ({ ...prev, visible: false }));
    }, 3000);
  }, []);

  // Derived columns
  const editableCols = useMemo<GridCol[]>(() => {
    const cols: GridCol[] = [
      { key: 'num', label: '#', letter: 'A', width: '48px', mono: true, align: 'center' },
      { key: 'title', label: 'タイトル', letter: 'B', width: '240px' },
      { key: 'artist', label: 'アーティスト', letter: 'C', width: '160px' },
    ];
    for (const def of OPTIONAL_COL_DEFS) {
      if (def.steOnly && mode !== 'ste') continue;
      if (!visibleCols[def.key]) continue;
      cols.push({
        key: def.key,
        label: def.label,
        letter: colIndexToLetter(cols.length),
        width: def.width,
        mono: def.mono,
        align: def.align,
        readOnly: def.readOnly,
      });
    }
    return cols;
  }, [mode, visibleCols]);

  // Visible rows
  const visibleSteRows = useMemo(() => {
    const q = steSearch.trim().toLowerCase();
    if (!q) return steTracks;
    return steTracks.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q) ||
        t.filename.toLowerCase().includes(q) ||
        t.comment.toLowerCase().includes(q) ||
        t.tagFormat.toLowerCase().includes(q)
    );
  }, [steTracks, steSearch]);

  const visibleRows = mode === 'cd' ? cdTracks : visibleSteRows;

  // Selection bounds
  const bounds = useMemo(() => {
    const maxR = Math.max(0, visibleRows.length - 1);
    const maxC = Math.max(0, editableCols.length - 1);
    const ar = Math.min(active.r, maxR);
    const ac = Math.min(active.c, maxC);
    const anr = Math.min(anchor.r, maxR);
    const anc = Math.min(anchor.c, maxC);
    return { r1: Math.min(anr, ar), r2: Math.max(anr, ar), c1: Math.min(anc, ac), c2: Math.max(anc, ac) };
  }, [active, anchor, visibleRows.length, editableCols.length]);

  // STE dirty calculation
  const steBaselineMap = useMemo(() => {
    const m = new Map<string, SteTrack>();
    steBaseline.forEach((b) => m.set(b.id, b));
    return m;
  }, [steBaseline]);

  const steDirtyStats = useMemo(() => {
    let dirtyRows = 0;
    let dirtyCells = 0;
    steTracks.forEach((tr) => {
      const base = steBaselineMap.get(tr.id);
      if (!base) return;
      let diffs = 0;
      STE_DIFF_KEYS.forEach((k) => {
        if ((tr[k] ?? '') !== (base[k] ?? '')) diffs++;
      });
      if (tr.coverChanged) diffs++;
      if (diffs > 0) {
        dirtyRows++;
        dirtyCells += diffs;
      }
    });
    return { dirtyRows, dirtyCells };
  }, [steTracks, steBaselineMap]);

  const getCellVal = (row: CdTrackRow | SteTrack, key: ColKey): string => {
    if (key === 'tagFormat' && mode === 'cd') {
      const ext = encoders.find((e) => e.id === codecId)?.extension || 'flac';
      return TAG_FAMILY_INFO[resolveTagFamilyForExtension(ext, steId3Version)].shortLabel;
    }
    const rec = row as unknown as Record<string, unknown>;
    return String(rec[key] ?? '');
  };

  const getBaseCellVal = (row: CdTrackRow | SteTrack, key: ColKey, rIdx: number): string => {
    if (key === 'tagFormat') return getCellVal(row, key);
    if (mode === 'cd') {
      const b = cdBaseline[rIdx];
      if (!b) return '';
      return String((b as unknown as Record<string, unknown>)[key] ?? '');
    }
    const b = steBaselineMap.get(row.id);
    if (!b) return '';
    return String((b as unknown as Record<string, unknown>)[key] ?? '');
  };

  const countRowDirty = (row: CdTrackRow | SteTrack, rIdx: number): number => {
    if (mode === 'cd') {
      const b = cdBaseline[rIdx];
      if (!b) return 0;
      return CD_DIFF_KEYS.reduce((n, k) => n + ((row as CdTrackRow)[k] !== b[k] ? 1 : 0), 0);
    }
    const st = row as SteTrack;
    const b = steBaselineMap.get(st.id);
    if (!b) return 0;
    let n = STE_DIFF_KEYS.reduce((acc, k) => acc + ((st[k] ?? '') !== (b[k] ?? '') ? 1 : 0), 0);
    if (st.coverChanged) n++;
    return n;
  };

  // History
  const pushHistory = useCallback(() => {
    setUndoStack((prev) => [
      ...prev.slice(-49),
      {
        cdAlbum: { ...cdAlbum },
        cdTracks: cdTracks.map((t) => ({ ...t })),
        steTracks: steTracks.map((t) => ({ ...t })),
      },
    ]);
    setRedoStack([]);
  }, [cdAlbum, cdTracks, steTracks]);

  const doUndo = useCallback(() => {
    setUndoStack((prev) => {
      if (prev.length === 0) return prev;
      const last = prev[prev.length - 1];
      setRedoStack((r) => [
        ...r,
        {
          cdAlbum: { ...cdAlbum },
          cdTracks: cdTracks.map((t) => ({ ...t })),
          steTracks: steTracks.map((t) => ({ ...t })),
        },
      ]);
      setCdAlbum(last.cdAlbum);
      setCdTracks(last.cdTracks);
      setSteTracks(last.steTracks);
      showToast('元に戻しました');
      return prev.slice(0, -1);
    });
  }, [cdAlbum, cdTracks, steTracks, showToast]);

  const doRedo = useCallback(() => {
    setRedoStack((prev) => {
      if (prev.length === 0) return prev;
      const next = prev[prev.length - 1];
      setUndoStack((u) => [
        ...u,
        {
          cdAlbum: { ...cdAlbum },
          cdTracks: cdTracks.map((t) => ({ ...t })),
          steTracks: steTracks.map((t) => ({ ...t })),
        },
      ]);
      setCdAlbum(next.cdAlbum);
      setCdTracks(next.cdTracks);
      setSteTracks(next.steTracks);
      showToast('やり直しました');
      return prev.slice(0, -1);
    });
  }, [cdAlbum, cdTracks, steTracks, showToast]);

  // Apply MetadataCandidate to CD grid
  const applyCandidate = useCallback(
    async (cand: MetadataCandidate, currentToc: CdTocInfo | null) => {
      const carry = pendingMultiDiscRef.current;
      const effectiveAlbum = carry?.album || cand.album;
      const effectiveArtist = carry?.albumArtist || cand.albumArtist;
      const effectiveDisc = carry ? `${carry.nextDisc}/${carry.totalDiscs}` : cand.disc || '1/1';
      setCdAlbum({
        album: effectiveAlbum,
        albumArtist: effectiveArtist,
        artistSort: carry?.artistSort || cand.artistSort || guessSortKey(effectiveArtist),
        albumSort: carry?.albumSort || cand.albumSort || guessSortKey(effectiveAlbum),
        year: carry?.year || cand.year,
        genre: carry?.genre || cand.genre,
        disc: effectiveDisc,
        catalog: carry?.catalog || cand.catalog,
        releaseId: cand.releaseId,
        releaseGroupId: cand.releaseGroupId || undefined,
      });

      const baseTracks = currentToc?.tracks ?? [];
      const emptyExt = {
        bpm: '',
        grouping: '',
        lyrics: '',
        arStatus: '' as const,
        arText: '',
        verifyStatus: '' as const,
        verifyText: '',
      };

      const merged: CdTrackRow[] =
        baseTracks.length > 0
          ? baseTracks.map((t, i) => {
              const mt = cand.tracks[i];
              return {
                id: `cd_trk_${t.trackNumber}`,
                trackNumber: t.trackNumber,
                startLba: t.startLba,
                lengthSectors: t.lengthSectors,
                num: String(t.trackNumber).padStart(2, '0'),
                title: mt?.title || `Track ${String(t.trackNumber).padStart(2, '0')}`,
                artist: mt?.artist || effectiveArtist,
                composer: mt?.composer || '',
                lyricist: mt?.lyricist || '',
                arranger: mt?.arranger || '',
                publisher: mt?.publisher || cand.publisher || '',
                comment: mt?.comment || cand.comment || '',
                titleSort: mt?.titleSort || '',
                ...emptyExt,
                duration: t.durationStr,
                checked: true,
                status: 'ready',
                progress: 0,
                speed: '',
                ratio: '',
              };
            })
          : cand.tracks.map((mt, i) => ({
              id: `cd_trk_${i + 1}`,
              trackNumber: i + 1,
              startLba: 0,
              lengthSectors: parseDurationSec(mt.duration) * 75,
              num: mt.num || String(i + 1).padStart(2, '0'),
              title: mt.title,
              artist: mt.artist || effectiveArtist,
              composer: mt.composer || '',
              lyricist: mt.lyricist || '',
              arranger: mt.arranger || '',
              publisher: mt.publisher || cand.publisher || '',
              comment: mt.comment || cand.comment || '',
              titleSort: mt.titleSort || '',
              ...emptyExt,
              duration: mt.duration,
              checked: true,
              status: 'ready',
              progress: 0,
              speed: '',
              ratio: '',
            }));

      setCdTracks(merged);
      setCdBaseline(merged.map((t) => ({ ...t })));

      // Automatically compute Japanese Sort readings (MS-IME + Wikipedia) in parallel with cover art
      const sortItems: SortReadingItem[] = [];
      if (!carry?.artistSort && effectiveArtist) {
        sortItems.push({ id: '__artist__', text: effectiveArtist, kind: 'artist' });
      }
      if (!carry?.albumSort && effectiveAlbum) {
        sortItems.push({ id: '__album__', text: effectiveAlbum, kind: 'album' });
      }
      merged.forEach((tr) => {
        if (!tr.titleSort && tr.title && !/^Track \d+$/i.test(tr.title)) {
          sortItems.push({ id: tr.id, text: tr.title, kind: 'title' });
        }
      });

      const sortPromise =
        sortItems.length > 0
          ? generateSortReadings({
              items: sortItems,
              script: optSortScript,
              useWikipedia: optSortUseWiki,
            }).catch(() => [])
          : Promise.resolve([]);

      setCoverFetching(true);
      if (carry?.coverUrl) {
        setCdCoverUrl(carry.coverUrl);
        setCdCoverMeta(`${carry.coverMeta} (前Disc引継)`);
      } else {
        setCdCoverUrl(null);
        setCdCoverMeta('ジャケット自動取得中...');
      }
      try {
        const [res, readings] = await Promise.all([
          carry?.coverUrl
            ? Promise.resolve(null)
            : autoFetchCover({
                coverUrl: cand.coverUrl,
                mbReleaseId: cand.source === 'musicbrainz' ? cand.releaseId : null,
                mbReleaseGroupId: cand.releaseGroupId || null,
                album: effectiveAlbum,
                artist: effectiveArtist,
                maxDim: optCoverMaxDim,
              }),
          sortPromise,
        ]);

        if (readings.length > 0) {
          const map = new Map(readings.map((r) => [r.id, r.reading]));
          const aRead = map.get('__artist__');
          const alRead = map.get('__album__');
          if (aRead || alRead) {
            setCdAlbum((prev) => ({
              ...prev,
              artistSort: aRead || prev.artistSort,
              albumSort: alRead || prev.albumSort,
            }));
          }
          setCdTracks((prev) =>
            prev.map((tr) => {
              const r = map.get(tr.id);
              return r && !tr.titleSort ? { ...tr, titleSort: r } : tr;
            })
          );
          setCdBaseline((prev) =>
            prev.map((tr) => {
              const r = map.get(tr.id);
              return r && !tr.titleSort ? { ...tr, titleSort: r } : tr;
            })
          );
        }

        if (res) {
          setCdCoverUrl(res.dataUrl);
          setCdCoverMeta(`${res.width}×${res.height} · ${res.source}`);
        } else if (!carry?.coverUrl) {
          setCdCoverMeta('未検出（「候補から選択」/ Google検索可）');
        }
        if (carry) {
          setPendingMultiDisc(null);
        }
      } catch {
        if (!carry?.coverUrl) setCdCoverMeta('未検出（「候補から選択」/ Google検索可）');
      } finally {
        setCoverFetching(false);
      }
    },
    [optCoverMaxDim, optSortScript, optSortUseWiki]
  );

  // Open Disc Inspector modal & run read-only SCSI/TOC/FS disc inspection
  const openDiscInspector = useCallback(
    async (driveOverride?: string) => {
      const target = driveOverride || selectedDrive;
      if (!target) {
        showToast('検査対象の光学ドライブが選択されていません', 'retry');
        return;
      }
      setDiscInspectorOpen(true);
      setDiscInspectLoading(true);
      setDiscInspectError('');
      try {
        const res = await inspectOpticalDisc(target);
        setDiscInspectData(res);
      } catch (err) {
        setDiscInspectData(null);
        setDiscInspectError(String(err));
      } finally {
        setDiscInspectLoading(false);
      }
    },
    [selectedDrive, showToast]
  );

  // Scan optical drive TOC + parallel CDDB lookup
  const scanDrive = useCallback(
    async (driveLetter: string) => {
      if (!driveLetter) return;
      cdHasRipResultsRef.current = false;
      setCdEjectedWithResults(false);
      setNonAudioMedia(null);
      lastNonAudioMediaKeyRef.current = '';
      setCdPhase('reading_toc');
      setDbCandidates([]);
      setCdCoverUrl(null);
      setCoverFetching(false);
      setCdCoverMeta('CD読込中...');
      setStatusMsg('CDのTOCを読み込み中...');
      try {
        const tocInfo = await readCdToc(driveLetter);
        setToc(tocInfo);
        const initialRows: CdTrackRow[] = tocInfo.tracks.map((t) => ({
          id: `cd_trk_${t.trackNumber}`,
          trackNumber: t.trackNumber,
          startLba: t.startLba,
          lengthSectors: t.lengthSectors,
          num: String(t.trackNumber).padStart(2, '0'),
          title: `Track ${String(t.trackNumber).padStart(2, '0')}`,
          artist: '',
          composer: '',
          titleSort: '',
          comment: '',
          publisher: '',
          bpm: '',
          lyricist: '',
          arranger: '',
          grouping: '',
          lyrics: '',
          duration: t.durationStr,
          checked: true,
          status: 'ready',
          progress: 0,
          speed: '',
          ratio: '',
          arStatus: '',
          arText: '',
          verifyStatus: '',
          verifyText: '',
        }));
        setCdTracks(initialRows);
        setCdBaseline(initialRows.map((t) => ({ ...t })));

        setCdPhase('looking_up_cddb');
        setCoverFetching(true);
        setCdCoverMeta('CDDB照合後に自動取得...');
        setStatusMsg('MusicBrainz / freedb日本語 / GnuDB を並列照合中...');

        const cands = await lookupCdMetadata(tocInfo);
        setDbCandidates(cands);
        setActiveCandIdx(0);
        if (cands.length > 0) {
          setCdPhase('matched');
          setStatusMsg(`${cands[0].sourceLabel} から取得完了（ジャケット確認中...）`);
          await applyCandidate(cands[0], tocInfo);
          setStatusMsg(`${cands[0].sourceLabel} からメタデータを取得しました`);
          showToast(`${cands[0].sourceLabel} から ${cands[0].tracks.length} 曲のタグを取得しました`, 'accurate');
        } else {
          setCoverFetching(false);
          setCdPhase('not_found');
          setCdCoverMeta('未検出（「規格品番 / iTunes検索」をお試しください）');
          setStatusMsg('TOC一致候補なし — 規格品番 / iTunes検索で補完できます');
          showToast('TOC未登録のCDです。「規格品番 / iTunes検索」から取得できます', 'retry');
        }
      } catch (err) {
        setCoverFetching(false);
        setToc(null);
        setCdTracks([]);
        setCdBaseline([]);
        setDbCandidates([]);
        const msg = String(err);
        // Probe whether a non-audio disc (DVD / Blu-ray / Data CD / Blank / Game disc) is inserted
        try {
          const info = await inspectOpticalDisc(driveLetter);
          if (info.mediaPresent && !info.isAudioRippable) {
            setDiscInspectData(info);
            const vol = info.volumeLabel || '';
            setNonAudioMedia({
              profile: info.mediaProfile,
              category: info.discCategory,
              label: info.discTitle,
              volumeLabel: vol,
              explanation: info.discExplanation,
            });
            lastNonAudioMediaKeyRef.current = `${info.mediaProfile}|${info.discCategory}|${vol}`;
            setCdPhase('no_disc');
            setCdCoverMeta(info.discTitle);
            setStatusMsg(msg);
            return;
          }
        } catch {
          // fall back to standard message below
        }
        setNonAudioMedia(null);
        setCdPhase(msg.includes('未挿入') || msg.includes('挿入されていない') ? 'no_disc' : 'error');
        setCdCoverMeta('CD未挿入');
        setStatusMsg(msg);
      }
    },
    [applyCandidate, showToast]
  );

  // Open dropped or CLI-passed folders/files directly in STE Folder Tag Editor mode
  const openPathsInSte = useCallback(
    async (paths: string[], label?: string) => {
      if (!paths || paths.length === 0) return;
      try {
        setStatusMsg('ドラッグ＆ドロップされた音楽ファイルを読み込み中...');
        const tracks = await scanDroppedPaths(paths);
        if (tracks.length === 0) {
          showToast('対応する音声ファイル（FLAC/MP3/M4A/WAV等）が見つかりませんでした', 'retry');
          return;
        }
        setSteFolder(label || (paths.length === 1 ? paths[0] : `${paths.length} 件のフォルダ/ファイル`));
        setSteTracks(tracks);
        setSteBaseline(tracks.map((t) => ({ ...t })));
        setMode('ste');
        setActive({ r: 0, c: 1 });
        setAnchor({ r: 0, c: 1 });
        setStatusMsg(`${tracks.length} ファイルをタグ編集モードで読み込みました`);
        showToast(`${tracks.length} ファイルを読み込みました（フォルダタグ編集）`, 'accurate');
      } catch (err) {
        showToast(`ファイル読み込み失敗: ${String(err)}`, 'fault');
      }
    },
    [showToast]
  );

  // Refresh optical drives, encoders & persisted settings on startup
  const refreshEnvironment = useCallback(async () => {
    setCdPhase('detecting_drives');
    setStatusMsg('光学ドライブとエンコーダを確認中...');
    try {
      const [saved, musicDir, encDir, encList, drvList, expMenu, startupPaths, histList] = await Promise.all([
        loadAppSettings(),
        getDefaultMusicDir(),
        getEncodersDir(),
        listEncoders(),
        listOpticalDrives(),
        getExplorerMenuStatus(),
        getStartupOpenPaths(),
        loadRipHistory(),
      ]);

      setExplorerMenuEnabled(expMenu);
      setRipHistory(histList);
      if (histList.length > 0) {
        setSelectedHistoryId((prev) => prev || histList[0].id);
        setLastLogText((prev) => prev || histList[0].logText);
        setLastOutputDir((prev) => prev || histList[0].outputDir);
      }

      let savedOutputDir = '';
      let savedCodecId = '';
      if (saved) {
        if (saved.theme === 'light' || saved.theme === 'dark') setTheme(saved.theme);
        if (saved.visibleCols) setVisibleCols(mergeVisibleCols(saved.visibleCols, saved.visibleColsVersion));
        if (saved.steId3Version === 'id3v23' || saved.steId3Version === 'id3v24' || saved.steId3Version === 'keep') {
          setSteId3Version(saved.steId3Version);
        }
        if (typeof saved.codecId === 'string' && saved.codecId) savedCodecId = saved.codecId;
        if (typeof saved.threads === 'number' && saved.threads > 0) setThreads(saved.threads);
        if (typeof saved.outputBaseDir === 'string' && saved.outputBaseDir.trim()) {
          savedOutputDir = saved.outputBaseDir;
          setOutputBaseDir(saved.outputBaseDir);
        }
        if (typeof saved.pathPattern === 'string' && saved.pathPattern.trim()) setPathPattern(saved.pathPattern);
        if (typeof saved.optAccurateRip === 'boolean') setOptAccurateRip(saved.optAccurateRip);
        if (typeof saved.optAutoEject === 'boolean') setOptAutoEject(saved.optAutoEject);
        if (typeof saved.optWriteCue === 'boolean') setOptWriteCue(saved.optWriteCue);
        if (typeof saved.optFolderJpg === 'boolean') setOptFolderJpg(saved.optFolderJpg);
        if (typeof saved.optCoverMaxDim === 'number') setOptCoverMaxDim(saved.optCoverMaxDim);
        if (saved.optExistingPolicy === 'skip' || saved.optExistingPolicy === 'overwrite') {
          setOptExistingPolicy(saved.optExistingPolicy);
        }
        if (typeof saved.optReadOffsetOverride === 'string') setOptReadOffsetOverride(saved.optReadOffsetOverride);
        if (saved.driveOffsets && typeof saved.driveOffsets === 'object' && !Array.isArray(saved.driveOffsets)) {
          const restoredOffsets: Record<string, number> = {};
          for (const [k, v] of Object.entries(saved.driveOffsets as Record<string, unknown>)) {
            if (typeof v === 'number' && Number.isFinite(v)) restoredOffsets[k] = Math.trunc(v);
          }
          setDriveOffsets(restoredOffsets);
        }
        if (saved.optSortScript === 'hiragana' || saved.optSortScript === 'katakana') {
          setOptSortScript(saved.optSortScript);
        }
        if (typeof saved.optSortUseWiki === 'boolean') setOptSortUseWiki(saved.optSortUseWiki);
        if (typeof saved.optReplayGain === 'boolean') setOptReplayGain(saved.optReplayGain);
        if (typeof saved.optAutoDetectCd === 'boolean') setOptAutoDetectCd(saved.optAutoDetectCd);
        if (
          saved.optMultiDiscMode === 'subfolder' ||
          saved.optMultiDiscMode === 'prefix' ||
          saved.optMultiDiscMode === 'normal'
        ) {
          setOptMultiDiscMode(saved.optMultiDiscMode);
        }
        if (typeof saved.optLyricsSynced === 'boolean') setOptLyricsSynced(saved.optLyricsSynced);
        if (typeof saved.playAutoNext === 'boolean') setPlayAutoNext(saved.playAutoNext);
        if (typeof saved.playVol === 'number' && saved.playVol >= 0 && saved.playVol <= 1) setPlayVol(saved.playVol);
      }

      if (!savedOutputDir) {
        setOutputBaseDir(musicDir);
      }
      setEncodersDir(encDir);
      setEncoders(encList);
      setDrives(drvList);

      const preferredCodec = savedCodecId ? encList.find((e) => e.id === savedCodecId && e.available) : undefined;
      const firstAvail = preferredCodec || encList.find((e) => e.available);
      if (firstAvail) setCodecId(firstAvail.id);

      settingsLoadedRef.current = true;

      // If launched via Windows Explorer right-click menu ("DiscSheet でタグ編集"), open those paths directly!
      if (startupPaths.length > 0) {
        await openPathsInSte(startupPaths);
      }

      const withCd = drvList.find((d) => d.hasAudioCd) || drvList[0];
      if (withCd) {
        setSelectedDrive(withCd.letter);
        if (withCd.hasAudioCd && startupPaths.length === 0) {
          await scanDrive(withCd.letter);
        } else if (!withCd.hasAudioCd) {
          setCdPhase('no_disc');
          setCdCoverMeta('CD未挿入');
          if (startupPaths.length === 0) {
            setStatusMsg('音楽CDを光学ドライブに挿入すると自動検知して読み込みます');
          }
        }
      } else {
        setCdPhase('no_disc');
        setCdCoverMeta('光学ドライブ未検出');
        if (startupPaths.length === 0) {
          setStatusMsg('光学ドライブが検出されませんでした');
        }
      }
    } catch (err) {
      settingsLoadedRef.current = true;
      setCdPhase('error');
      setStatusMsg(String(err));
    }
  }, [scanDrive, openPathsInSte]);

  useEffect(() => {
    refreshEnvironment();
  }, [refreshEnvironment]);

  // Native Tauri Window Drag & Drop (folders or audio files -> auto-switch to STE mode!)
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let alive = true;
    onWindowFileDrop((ev) => {
      if (!alive) return;
      if (ev.type === 'enter' || ev.type === 'over') {
        setDragOverWindow(true);
      } else if (ev.type === 'leave') {
        setDragOverWindow(false);
      } else if (ev.type === 'drop') {
        setDragOverWindow(false);
        const paths = ev.paths || [];
        if (paths.length === 0) return;
        // Let single image file drops be handled by the cover art dropzone when user drops an image
        const isOnlyImages = paths.every((p) => /\.(jpe?g|png|webp|bmp)$/i.test(p));
        if (isOnlyImages) return;
        openPathsInSte(paths);
      }
    }).then((fn) => {
      if (alive) unlisten = fn;
      else fn();
    });
    return () => {
      alive = false;
      if (unlisten) unlisten();
    };
  }, [openPathsInSte]);

  // Automatic CD insertion / disc-swap detection (polls lightweight TOC check every 3.5s when idle in CD mode)
  const lastKnownDiscIdRef = useRef<string>('');
  useEffect(() => {
    if (toc?.cddbDiscId) {
      lastKnownDiscIdRef.current = toc.cddbDiscId;
    } else if (cdPhase === 'no_disc') {
      lastKnownDiscIdRef.current = '';
    }
  }, [toc?.cddbDiscId, cdPhase]);

  useEffect(() => {
    if (!optAutoDetectCd || mode !== 'cd' || !selectedDrive || ripping || cdLoading) return;
    let busy = false;
    const timer = window.setInterval(async () => {
      if (busy) return;
      busy = true;
      try {
        const st = await checkDriveMediaState(selectedDrive);
        const prevId = lastKnownDiscIdRef.current;
        if (st.hasAudioCd && st.cddbDiscId && st.cddbDiscId !== prevId) {
          lastKnownDiscIdRef.current = st.cddbDiscId;
          lastNonAudioMediaKeyRef.current = '';
          setNonAudioMedia(null);
          showToast(`音楽CD（${st.trackCount}曲）の挿入を自動検知しました`, 'accurate');
          listOpticalDrives().then(setDrives).catch(() => {});
          await scanDrive(selectedDrive);
        } else if (!st.hasAudioCd) {
          if (prevId) {
            lastKnownDiscIdRef.current = '';
            if (cdHasRipResultsRef.current) {
              // Keep completed rip results visible on screen after eject until the next CD is inserted!
              setCdEjectedWithResults(true);
              setStatusMsg('取込完了済みの結果を保持中（CD排出済）— 次のCDを挿入すると自動で切り替わります');
            } else {
              setToc(null);
              setCdTracks([]);
              setCdBaseline([]);
              setDbCandidates([]);
              setCdPhase('no_disc');
              setCdCoverMeta('CD未挿入');
              setStatusMsg('CDが排出されました（次のCDを挿入すると自動で読み込みます）');
            }
          }
          if (st.mediaPresent) {
            const key = st.mediaKey || `${st.mediaProfile || ''}|${st.discCategory || ''}|${st.volumeLabel || ''}`;
            if (key && key !== lastNonAudioMediaKeyRef.current) {
              lastNonAudioMediaKeyRef.current = key;
              const vol = st.volumeLabel ? `『${st.volumeLabel}』` : '';
              const label = st.discLabel || '非音楽メディア';
              setNonAudioMedia({
                profile: st.mediaProfile || '',
                category: st.discCategory || 'unknown',
                label,
                volumeLabel: st.volumeLabel || '',
              });
              listOpticalDrives().then(setDrives).catch(() => {});
              showToast(`${label}${vol}を検出しました（音楽CDではないため対象外）`, 'retry');
            }
          } else if (lastNonAudioMediaKeyRef.current) {
            lastNonAudioMediaKeyRef.current = '';
            setNonAudioMedia(null);
            listOpticalDrives().then(setDrives).catch(() => {});
          }
        }
      } catch {
        // ignore transient drive busy states
      } finally {
        busy = false;
      }
    }, 3500);
    return () => window.clearInterval(timer);
  }, [optAutoDetectCd, mode, selectedDrive, ripping, cdLoading, scanDrive, showToast]);

  // Auto-save all user preferences (including visible tag columns & calibrated drive offsets!) to %APPDATA%\DiscSheet\settings.json & localStorage
  useEffect(() => {
    if (!settingsLoadedRef.current) return;
    const timer = window.setTimeout(() => {
      saveAppSettings({
        theme,
        visibleCols,
        visibleColsVersion: VISIBLE_COLS_SCHEMA_VERSION,
        steId3Version,
        codecId,
        threads,
        outputBaseDir,
        pathPattern,
        optAccurateRip,
        optAutoEject,
        optWriteCue,
        optFolderJpg,
        optCoverMaxDim,
        optExistingPolicy,
        optReadOffsetOverride,
        driveOffsets,
        optSortScript,
        optSortUseWiki,
        optReplayGain,
        optAutoDetectCd,
        optMultiDiscMode,
        optLyricsSynced,
        playAutoNext,
        playVol,
      });
    }, 250);
    return () => window.clearTimeout(timer);
  }, [
    theme,
    visibleCols,
    steId3Version,
    codecId,
    threads,
    outputBaseDir,
    pathPattern,
    optAccurateRip,
    optAutoEject,
    optWriteCue,
    optFolderJpg,
    optCoverMaxDim,
    optExistingPolicy,
    optReadOffsetOverride,
    driveOffsets,
    optSortScript,
    optSortUseWiki,
    optReplayGain,
    optAutoDetectCd,
    optMultiDiscMode,
    optLyricsSynced,
    playAutoNext,
    playVol,
  ]);

  // Software version & GitHub Releases auto-update handlers
  const runUpdateCheck = useCallback(
    async (silent = false) => {
      setUpdateChecking(true);
      try {
        const res = await checkForUpdates();
        setUpdateInfo(res);
        setAppVersion(res.currentVersion);
        if (!silent) {
          if (res.hasUpdate) {
            setUpdateModalOpen(true);
            showToast(`新しいバージョン v${res.latestVersion} が見つかりました`, 'accurate');
          } else if (res.authRequired) {
            showToast(res.message, 'retry');
          } else {
            showToast(res.message, 'accurate');
          }
        }
      } catch (err) {
        if (!silent) {
          showToast(String(err), 'fault');
        }
      } finally {
        setUpdateChecking(false);
      }
    },
    [showToast]
  );

  const handleStartUpdateInstall = useCallback(async () => {
    if (!updateInfo || !updateInfo.downloadUrl || !updateInfo.assetName) {
      showToast('ダウンロード可能なインストーラが見つかりません', 'fault');
      return;
    }
    setUpdateInstalling(true);
    setUpdateProgress({ downloaded: 0, total: updateInfo.assetSize || 0, percent: 0, stage: 'downloading' });
    try {
      await downloadAndInstallUpdate({
        assetName: updateInfo.assetName,
        assetApiUrl: updateInfo.assetApiUrl,
        downloadUrl: updateInfo.downloadUrl,
      });
    } catch (err) {
      setUpdateInstalling(false);
      setUpdateProgress(null);
      showToast(`アップデート失敗: ${String(err)}`, 'fault');
    }
  }, [updateInfo, showToast]);

  const handleSaveGithubToken = useCallback(
    async (tokenValue: string | null) => {
      try {
        const st = await saveUpdaterToken(tokenValue);
        setUpdaterConfig(st);
        setGithubTokenInput('');
        showToast(
          st.hasToken ? 'GitHubトークンを保存しました。最新版を確認します...' : 'GitHubトークンをクリアしました',
          'accurate'
        );
        if (st.hasToken) {
          await runUpdateCheck(false);
        }
      } catch (err) {
        showToast(String(err), 'fault');
      }
    },
    [runUpdateCheck, showToast]
  );

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let alive = true;

    getAppVersion()
      .then((v) => {
        if (alive && v) setAppVersion(v);
      })
      .catch(() => {});
    getUpdaterConfig()
      .then((cfg) => {
        if (alive) setUpdaterConfig(cfg);
      })
      .catch(() => {});

    onUpdateProgress((ev) => {
      if (alive) setUpdateProgress(ev);
    }).then((fn) => {
      if (alive) unlisten = fn;
      else fn();
    });

    // Silent background check 2 seconds after startup
    const timer = window.setTimeout(() => {
      if (alive) {
        runUpdateCheck(true);
      }
    }, 2000);

    return () => {
      alive = false;
      window.clearTimeout(timer);
      if (unlisten) unlisten();
    };
  }, [runUpdateCheck]);

  // Detect already-ripped output files on disk (debounced)
  const activeCodec = encoders.find((e) => e.id === codecId) || encoders[0];
  const cdTrackSignature = useMemo(
    () => cdTracks.map((t) => `${t.trackNumber}:${t.num}:${t.title}`).join('|'),
    [cdTracks]
  );

  useEffect(() => {
    if (ripping || cdTracks.length === 0 || !outputBaseDir) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const res = await checkExistingRipFiles({
          outputBaseDir,
          pathPattern,
          extension: activeCodec?.extension || 'flac',
          album: cdAlbum.album,
          albumArtist: cdAlbum.albumArtist,
          year: cdAlbum.year,
          disc: cdAlbum.disc,
          multiDiscMode: optMultiDiscMode,
          tracks: cdTracks.map((t) => ({
            trackNumber: t.trackNumber,
            num: t.num,
            title: t.title,
            artist: t.artist,
          })),
        });
        if (cancelled) return;
        const map = new Map(res.map((r) => [r.trackNumber, r]));
        setCdTracks((prev) => {
          let changed = false;
          const next = prev.map((tr) => {
            const info = map.get(tr.trackNumber);
            if (!info) return tr;
            // Preserve active/done/error states from the current session
            if (tr.status === 'done' || tr.status === 'reading' || tr.status === 'retry' || tr.status === 'encoding') {
              return tr;
            }
            const nextStatus = info.exists ? ('existing' as const) : tr.status === 'existing' ? ('ready' as const) : tr.status;
            const nextOut = info.exists ? info.filePath : undefined;
            if (tr.status !== nextStatus || tr.outputPath !== nextOut) {
              changed = true;
              return { ...tr, status: nextStatus, outputPath: nextOut };
            }
            return tr;
          });
          return changed ? next : prev;
        });
      } catch {
        // Ignore check failures outside Tauri
      }
    }, 350);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [ripping, cdTrackSignature, outputBaseDir, pathPattern, activeCodec?.extension, cdAlbum.album, cdAlbum.albumArtist, cdAlbum.year]);

  // Subscribe to real Rust rip-progress events
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    onRipProgress((ev) => {
      setCdTracks((prev) =>
        prev.map((tr) =>
          tr.trackNumber === ev.trackNumber
            ? {
                ...tr,
                status: ev.status,
                progress: ev.progress,
                speed: ev.speed || tr.speed,
                ratio: ev.ratio || tr.ratio,
                arStatus: ev.arStatus || tr.arStatus,
                arText: ev.arText || tr.arText,
                verifyStatus: ev.verifyStatus || tr.verifyStatus,
                verifyText: ev.verifyText || tr.verifyText,
                outputPath: ev.outputPath || tr.outputPath,
                error: ev.error || undefined,
              }
            : tr
        )
      );
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Open STE Folder via native Windows Folder Picker
  const handleOpenSteFolder = async () => {
    const dir = await pickFolderDialog('タグ編集する音楽フォルダを選択');
    if (!dir) return;
    try {
      setStatusMsg('フォルダをスキャン中...');
      const loaded = await scanMusicFolder(dir);
      const normalized = loaded.map((t) => ({ ...t, checked: true, justSaved: false, lockedError: '', coverChanged: false }));
      setSteFolder(dir);
      setSteTracks(normalized);
      setSteBaseline(normalized.map((t) => ({ ...t })));
      setActive({ r: 0, c: 1 });
      setAnchor({ r: 0, c: 1 });
      setStatusMsg(`${normalized.length} ファイルを読み込みました`);
      showToast(`${normalized.length} 件の音声ファイルを読み込みました`, 'accurate');
    } catch (err) {
      showToast(`フォルダ読込エラー: ${String(err)}`, 'fault');
    }
  };

  // Post-rip FLAC integrity check (flac -t MD5 & frame verification)
  const handleVerifySteFiles = async () => {
    if (steVerifying || visibleSteRows.length === 0) return;
    setSteVerifying(true);
    setStatusMsg(`FLAC整合性チェック実行中 (${visibleSteRows.length}ファイル)...`);
    try {
      const items: [string, string][] = visibleSteRows.map((t) => [t.id, t.filePath]);
      const results = await verifyAudioFiles(items);
      const resMap = new Map(results.map((r) => [r.id, r]));
      let ok = 0;
      let fail = 0;
      let skipped = 0;
      results.forEach((r) => {
        if (r.status === 'ok') ok++;
        else if (r.status === 'fail') fail++;
        else skipped++;
      });
      setSteTracks((prev) =>
        prev.map((tr) => {
          const r = resMap.get(tr.id);
          return r ? { ...tr, verifyStatus: r.status, verifyDetail: r.detail } : tr;
        })
      );
      if (fail > 0) {
        setStatusMsg(`FLAC検証完了: 正常 ${ok}件 / 破損・不一致 ${fail}件`);
        showToast(`検証エラーが ${fail} ファイル検出されました`, 'fault');
      } else {
        setStatusMsg(`FLAC検証完了: ${ok}件 MD5完全一致 ✓${skipped > 0 ? `（非FLAC ${skipped}件除外）` : ''}`);
        showToast(`全 ${ok} ファイルの FLAC MD5・フレーム整合性を確認しました ✓`, 'accurate');
      }
    } catch (err) {
      showToast(`FLAC検証エラー: ${String(err)}`, 'fault');
    } finally {
      setSteVerifying(false);
    }
  };

  // Save STE modified tracks to REAL files on disk (Ctrl+S)
  const mp3NeedsId3Convert = useMemo(() => {
    if (steId3Version === 'keep') return false;
    const expected = steId3Version === 'id3v23' ? 'ID3v2.3' : 'ID3v2.4';
    return steTracks.some(
      (t) => t.filePath.toLowerCase().endsWith('.mp3') && !t.tagFormat.includes(expected)
    );
  }, [steTracks, steId3Version]);

  const handleSaveSte = useCallback(async () => {
    if (steSaving) return;
    if (steDirtyStats.dirtyRows === 0 && !mp3NeedsId3Convert) return;

    const expectedId3 = steId3Version === 'id3v23' ? 'ID3v2.3' : steId3Version === 'id3v24' ? 'ID3v2.4' : '';
    const toSave: SteSaveItem[] = [];
    steTracks.forEach((tr) => {
      const base = steBaselineMap.get(tr.id);
      if (!base) return;
      const changed = STE_DIFF_KEYS.some((k) => (tr[k] ?? '') !== (base[k] ?? '')) || Boolean(tr.coverChanged);
      const isMp3NeedsConvert =
        Boolean(expectedId3) &&
        tr.filePath.toLowerCase().endsWith('.mp3') &&
        !tr.tagFormat.includes(expectedId3);
      if (!changed && !isMp3NeedsConvert) return;
      toSave.push({
        id: tr.id,
        originalPath: base.filePath,
        newFilename: tr.filename,
        album: tr.album,
        albumArtist: tr.albumArtist,
        artistSort: tr.artistSort,
        albumSort: tr.albumSort,
        year: tr.year,
        genre: tr.genre,
        disc: tr.disc,
        catalog: tr.catalog,
        num: tr.num,
        title: tr.title,
        artist: tr.artist,
        composer: tr.composer,
        titleSort: tr.titleSort,
        comment: tr.comment,
        publisher: tr.publisher,
        bpm: tr.bpm,
        lyricist: tr.lyricist,
        arranger: tr.arranger,
        grouping: tr.grouping,
        lyrics: tr.lyrics,
        id3Version: steId3Version,
        coverDataUrl: tr.coverDataUrl,
        coverChanged: Boolean(tr.coverChanged),
      });
    });
    if (toSave.length === 0) return;

    setSteSaving(true);
    try {
      const results = await saveSteTracks(toSave, optCoverMaxDim);
      const resMap = new Map(results.map((r) => [r.id, r]));
      let okCount = 0;
      let errCount = 0;

      const nextTracks = steTracks.map((tr) => {
        const res = resMap.get(tr.id);
        if (!res) return tr;
        if (res.ok) {
          okCount++;
          const newFname = res.newPath.split(/[\\/]/).pop() || tr.filename;
          return {
            ...tr,
            filePath: res.newPath,
            filename: newFname,
            tagFormat: res.tagFormat || tr.tagFormat,
            justSaved: true,
            lockedError: '',
            coverChanged: false,
          };
        }
        errCount++;
        return { ...tr, lockedError: res.error || '書き込み失敗', justSaved: false };
      });

      const nextBaseline = steBaseline.map((b) => {
        const res = resMap.get(b.id);
        if (!res || !res.ok) return b;
        const updated = nextTracks.find((t) => t.id === b.id);
        return updated ? { ...updated, justSaved: false } : b;
      });

      setSteTracks(nextTracks);
      setSteBaseline(nextBaseline);

      if (errCount > 0) {
        showToast(`${okCount}曲保存 / ${errCount}曲は書込失敗（他アプリ使用中など）`, 'fault');
      } else {
        showToast(`${okCount}曲の実ファイルへタグを書き込みました`, 'accurate');
      }

      window.setTimeout(() => {
        setSteTracks((prev) => prev.map((t) => ({ ...t, justSaved: false })));
      }, 1800);
    } catch (err) {
      showToast(`保存エラー: ${String(err)}`, 'fault');
    } finally {
      setSteSaving(false);
    }
  }, [steSaving, steId3Version, mp3NeedsId3Convert, steDirtyStats.dirtyRows, steTracks, steBaseline, steBaselineMap, optCoverMaxDim, showToast]);

  // Execute rip for a given subset of tracks
  const runRipForTracks = async (
    targets: CdTrackRow[],
    opts: { existingPolicy: 'skip' | 'overwrite'; writeCue: boolean; autoEject: boolean; label: string }
  ) => {
    if (!toc || targets.length === 0) {
      showToast('音楽CDを読み込み、リッピングするトラックを選択してください', 'retry');
      return;
    }

    // Stop any active CD preview stream before ripping so optical drive isn't contested
    if (playingTrack?.source === 'cd') {
      audioRef.current?.pause();
      if (audioRef.current) audioRef.current.src = '';
      setPlayingTrack(null);
    }

    const parsedManualOffset = optReadOffsetOverride.trim() !== '' ? parseInt(optReadOffsetOverride.trim(), 10) : NaN;
    const calibratedForDrive = driveOffsets[toc.driveLabel];
    const effectiveReadOffset = Number.isFinite(parsedManualOffset)
      ? parsedManualOffset
      : typeof calibratedForDrive === 'number'
      ? calibratedForDrive
      : toc.readOffset;

    const targetNums = new Set(targets.map((t) => t.trackNumber));
    setRipping(true);
    setEditing(null);
    // Only reset target tracks (preserve already completed/existing tracks!)
    setCdTracks((prev) =>
      prev.map((t) =>
        targetNums.has(t.trackNumber)
          ? {
              ...t,
              status: 'ready',
              progress: 0,
              speed: '',
              ratio: '',
              arStatus: '',
              arText: '',
              verifyStatus: '',
              verifyText: '',
              error: undefined,
            }
          : t
      )
    );
    setStatusMsg(`${opts.label} (${targets.length}曲)...`);

    try {
      const res = await startCdRip({
        driveLetter: toc.driveLetter,
        driveLabel: toc.driveLabel,
        readOffset: effectiveReadOffset,
        cddbDiscId: toc.cddbDiscId,
        arId1: toc.arId1,
        arId2: toc.arId2,
        totalTracksOnDisc: toc.tracks.length,
        discLeadoutLba: toc.leadoutLba,
        codecId,
        threads,
        outputBaseDir,
        pathPattern,
        writeCue: opts.writeCue,
        accurateRip: optAccurateRip,
        autoEject: opts.autoEject,
        saveFolderJpg: optFolderJpg,
        coverMaxDim: optCoverMaxDim,
        existingPolicy: opts.existingPolicy,
        id3Version: steId3Version,
        addReplayGain: optReplayGain,
        multiDiscMode: optMultiDiscMode,
        album: cdAlbum.album,
        albumArtist: cdAlbum.albumArtist,
        artistSort: cdAlbum.artistSort,
        albumSort: cdAlbum.albumSort,
        year: cdAlbum.year,
        genre: cdAlbum.genre,
        disc: cdAlbum.disc,
        catalog: cdAlbum.catalog,
        coverDataUrl: cdCoverUrl,
        tracks: targets.map((t) => ({
          trackNumber: t.trackNumber,
          startLba: t.startLba,
          lengthSectors: t.lengthSectors,
          num: t.num,
          title: t.title,
          artist: t.artist,
          composer: t.composer,
          titleSort: t.titleSort,
          comment: t.comment,
          publisher: t.publisher,
          bpm: t.bpm,
          lyricist: t.lyricist,
          arranger: t.arranger,
          grouping: t.grouping,
          lyrics: t.lyrics,
          duration: t.duration,
        })),
      });

      setLastLogText(res.logText);
      setLastOutputDir(res.outputDir);
      cdHasRipResultsRef.current = true;
      if (res.historyEntry) {
        const entry = res.historyEntry;
        setRipHistory((prev) => [entry, ...prev.filter((h) => h.id !== entry.id)].slice(0, 200));
        setSelectedHistoryId(entry.id);
      }
      if (res.ejected) {
        // Keep completed rip results visible on screen after auto-eject until next disc is inserted!
        lastKnownDiscIdRef.current = '';
        setCdEjectedWithResults(true);
      }
      const skipSuffix = res.skippedTracks > 0 ? ` / 既存スキップ ${res.skippedTracks}曲` : '';
      const rgSuffix = res.replayGainApplied ? ' · ReplayGain済' : '';

      // Multi-disc automatic continuity: if ripping Disc 1/2 (cur < total), arm Disc 2/2 carry-over!
      const { cur: curDisc, total: totDisc } = parseDiscNumbers(cdAlbum.disc);
      if (totDisc > 1 && curDisc < totDisc) {
        setPendingMultiDisc({
          nextDisc: curDisc + 1,
          totalDiscs: totDisc,
          album: cdAlbum.album,
          albumArtist: cdAlbum.albumArtist,
          artistSort: cdAlbum.artistSort,
          albumSort: cdAlbum.albumSort,
          year: cdAlbum.year,
          genre: cdAlbum.genre,
          catalog: cdAlbum.catalog,
          coverUrl: cdCoverUrl,
          coverMeta: cdCoverMeta,
        });
      }

      setStatusMsg(
        res.ejected
          ? `完了 (${res.completedTracks}曲${skipSuffix}${rgSuffix}) · トレイ排出済（結果を保持表示中）`
          : `完了 (${res.completedTracks}曲${skipSuffix}${rgSuffix})`
      );
      showToast(
        totDisc > 1 && curDisc < totDisc
          ? `Disc ${curDisc}/${totDisc} 完了${rgSuffix}！Disc ${curDisc + 1}/${totDisc} を挿入すると情報を引き継いで自動読込します`
          : res.ejected
          ? `${res.completedTracks}曲のリッピング完了${skipSuffix}${rgSuffix}！結果はそのまま確認・履歴閲覧できます`
          : `${res.completedTracks}曲のリッピングが完了しました${skipSuffix}${rgSuffix}`,
        'accurate'
      );
    } catch (err) {
      setStatusMsg(`中断 / エラー: ${String(err)}`);
      showToast(String(err), 'fault');
    } finally {
      setRipping(false);
    }
  };

  // Clear retained post-eject rip results manually
  const handleClearEjectedResults = () => {
    cdHasRipResultsRef.current = false;
    setCdEjectedWithResults(false);
    lastKnownDiscIdRef.current = '';
    setToc(null);
    setCdTracks([]);
    setCdBaseline([]);
    setDbCandidates([]);
    setCdPhase('no_disc');
    setCdCoverMeta('CD未挿入');
    setStatusMsg('音楽CDを光学ドライブに挿入すると自動検知して読み込みます');
  };

  // Auto-calibrate optical drive Read Offset via AccurateRip frame-450 offset CRC
  const handleCalibrateDriveOffset = async () => {
    if (!selectedDrive || calibratingOffset || ripping) return;
    setCalibratingOffset(true);
    setCalibrationResult(null);
    setStatusMsg('市販CDからドライブの正確な Read Offset を自動検出中...');
    try {
      const res = await calibrateDriveOffset(selectedDrive);
      setCalibrationResult(res);
      setDriveOffsets((prev) => ({ ...prev, [res.driveLabel]: res.detectedOffset }));
      // Clear manual override so the newly calibrated per-drive offset takes effect immediately
      setOptReadOffsetOverride('');
      setStatusMsg(res.message);
      showToast(`${res.message}（自動保存しました）`, 'accurate');
    } catch (err) {
      const msg = String(err);
      setStatusMsg(`オフセット検出失敗: ${msg}`);
      showToast(msg, 'retry');
    } finally {
      setCalibratingOffset(false);
    }
  };

  // Start / Cancel Real CD Rip
  const handleStartOrCancelRip = async () => {
    if (ripping) {
      await cancelCdRip();
      setRipping(false);
      setStatusMsg('リッピングを中止しました（完了済み曲は保持されています）');
      showToast('リッピングを中止しました（未完了の曲だけ再開できます）', 'retry');
      return;
    }

    const targets = cdTracks.filter((t) => t.checked);
    await runRipForTracks(targets, {
      existingPolicy: optExistingPolicy,
      writeCue: optWriteCue,
      autoEject: optAutoEject,
      label: 'リッピング開始',
    });
  };

  // Re-rip a single specific track (always overwrites just that track, no eject)
  const handleRipSingleTrack = async (track: CdTrackRow) => {
    if (ripping) return;
    await runRipForTracks([track], {
      existingPolicy: 'overwrite',
      writeCue: false,
      autoEject: false,
      label: `Track ${track.num} を単独再リッピング`,
    });
  };

  // Select only unfinished tracks (for resuming after interruption or skipping existing)
  const handleSelectUnfinished = () => {
    setCdTracks((prev) =>
      prev.map((tr) => ({
        ...tr,
        checked: tr.status !== 'done' && tr.status !== 'existing' && tr.status !== 'skipped',
      }))
    );
    showToast('未取得・未完了のトラックのみ選択しました');
  };

  // Mutate visible cell(s) cleanly
  const updateCells = useCallback(
    (updater: (row: CdTrackRow | SteTrack, rIdx: number) => void, recordUndo = true) => {
      if (recordUndo) pushHistory();
      if (mode === 'cd') {
        setCdTracks((prev) =>
          prev.map((tr, i) => {
            const copy = { ...tr };
            updater(copy, i);
            return copy;
          })
        );
      } else {
        const visibleIds = new Set(visibleSteRows.map((v) => v.id));
        const idxMap = new Map(visibleSteRows.map((v, i) => [v.id, i]));
        setSteTracks((prev) =>
          prev.map((tr) => {
            if (!visibleIds.has(tr.id)) return tr;
            const copy = { ...tr, justSaved: false };
            updater(copy, idxMap.get(tr.id)!);
            return copy;
          })
        );
      }
    },
    [mode, visibleSteRows, pushHistory]
  );

  // Active Inspector Album metadata
  const activeSteRow = mode === 'ste' ? visibleSteRows[active.r] || visibleSteRows[0] || null : null;
  const inspectorAlbum: AlbumMeta =
    mode === 'cd'
      ? cdAlbum
      : activeSteRow
      ? {
          album: activeSteRow.album,
          albumArtist: activeSteRow.albumArtist,
          artistSort: activeSteRow.artistSort,
          albumSort: activeSteRow.albumSort,
          year: activeSteRow.year,
          genre: activeSteRow.genre,
          disc: activeSteRow.disc,
          catalog: activeSteRow.catalog,
        }
      : EMPTY_ALBUM;

  const updateInspectorField = (field: keyof AlbumMeta, value: string) => {
    if (mode === 'cd') {
      setCdAlbum((prev) => ({ ...prev, [field]: value }));
    } else if (activeSteRow) {
      const targetFolder = activeSteRow.folder;
      setSteTracks((prev) =>
        prev.map((t) => (t.folder === targetFolder ? { ...t, [field]: value, justSaved: false } : t))
      );
    }
  };

  // Cover art handler (drop, file picker, Ctrl+V)
  const applyCoverBlob = useCallback(
    async (blob: Blob, sourceLabel: string) => {
      const reader = new FileReader();
      reader.onload = async (ev) => {
        const rawUrl = String(ev.target?.result || '');
        if (!rawUrl) return;
        try {
          const resized = await resizeCoverDataUrl(rawUrl, optCoverMaxDim);
          const metaLabel = `${resized.width}×${resized.height} · ${sourceLabel}`;
          if (mode === 'cd') {
            setCdCoverUrl(resized.dataUrl);
            setCdCoverMeta(metaLabel);
          } else if (activeSteRow) {
            const targetFolder = activeSteRow.folder;
            setSteTracks((prev) =>
              prev.map((t) =>
                t.folder === targetFolder
                  ? { ...t, coverDataUrl: resized.dataUrl, coverInfo: metaLabel, coverChanged: true, justSaved: false }
                  : t
              )
            );
          }
          showToast(`ジャケットを ${resized.width}×${resized.height} に最適化して適用しました`, 'accurate');
        } catch (err) {
          showToast(`画像最適化エラー: ${String(err)}`, 'fault');
        }
      };
      reader.readAsDataURL(blob);
    },
    [mode, activeSteRow, optCoverMaxDim, showToast]
  );

  // Global keyboard shortcuts (Ctrl+S, image/TSV paste with Excel single-value multi-cell fill)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
        e.preventDefault();
        if (mode === 'ste') handleSaveSte();
        else showToast('CDモードではリッピング時にタグが書き込まれます');
      }
    };
    const onPaste = (e: ClipboardEvent) => {
      const items = e.clipboardData?.items;
      if (items) {
        for (const item of Array.from(items)) {
          if (item.type.startsWith('image/')) {
            const file = item.getAsFile();
            if (file) {
              e.preventDefault();
              applyCoverBlob(file, 'クリップボード貼付');
              return;
            }
          }
        }
      }
      const tag = document.activeElement?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA') return;
      const text = e.clipboardData?.getData('text/plain');
      if (!text || ripping || visibleRows.length === 0) return;
      e.preventDefault();
      const parsed = text.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n').map((l) => l.split('\t'));
      let pasted = 0;

      // Excel behavior: pasting a single value into a multi-cell selection fills ALL selected cells!
      const isSingleValue = parsed.length === 1 && parsed[0].length === 1;
      const isMultiSelection = bounds.r2 > bounds.r1 || bounds.c2 > bounds.c1;

      if (isSingleValue && isMultiSelection) {
        const val = parsed[0][0].trim();
        updateCells((row, rIdx) => {
          if (rIdx < bounds.r1 || rIdx > bounds.r2) return;
          for (let c = bounds.c1; c <= bounds.c2; c++) {
            const col = editableCols[c];
            if (!col || col.readOnly) continue;
            (row as unknown as Record<string, unknown>)[col.key] = val;
            pasted++;
          }
        });
      } else {
        updateCells((row, rIdx) => {
          const ri = rIdx - bounds.r1;
          if (ri < 0 || ri >= parsed.length) return;
          parsed[ri].forEach((val, ci) => {
            const col = editableCols[bounds.c1 + ci];
            if (!col || col.readOnly) return;
            (row as unknown as Record<string, unknown>)[col.key] = val.trim();
            pasted++;
          });
        });
      }
      showToast(`${pasted}セルへ貼り付けました`, 'accurate');
    };
    const onMouseUp = () => {
      if (fillDrag) {
        const { startR, endR, col } = fillDrag;
        setFillDrag(null);
        if (startR !== endR && visibleRows[startR]) {
          const colDef = editableCols[col];
          if (colDef && !colDef.readOnly) {
            const seed = getCellVal(visibleRows[startR], colDef.key);
            const step = endR > startR ? 1 : -1;
            const isNum = colDef.key === 'num' && /^\d+$/.test(seed);
            const baseNum = isNum ? parseInt(seed, 10) : 0;
            updateCells((row, rIdx) => {
              const inSpan = step > 0 ? rIdx > startR && rIdx <= endR : rIdx < startR && rIdx >= endR;
              if (!inSpan) return;
              const nextVal = isNum ? String(Math.max(1, baseNum + (rIdx - startR))).padStart(2, '0') : seed;
              (row as unknown as Record<string, unknown>)[colDef.key] = nextVal;
            });
            setAnchor({ r: Math.min(startR, endR), c: col });
            setActive({ r: Math.max(startR, endR), c: col });
            showToast(`オートフィル適用（${Math.abs(endR - startR)}セル）`);
          }
        }
      }
      setIsSelecting(false);
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('paste', onPaste);
    window.addEventListener('mouseup', onMouseUp);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('paste', onPaste);
      window.removeEventListener('mouseup', onMouseUp);
    };
  }, [mode, handleSaveSte, applyCoverBlob, ripping, bounds, editableCols, fillDrag, visibleRows, updateCells, showToast]);

  // Grid keyboard navigation (Full Excel shortcuts: Ctrl+Enter, Ctrl+D, Ctrl+R, Ctrl+A, Ctrl+C/V/Z/Y/H, F2, Delete)
  const handleGridKeyDown = (e: React.KeyboardEvent) => {
    if (editing || visibleRows.length === 0) return;
    const mod = e.ctrlKey || e.metaKey;
    const lower = e.key.toLowerCase();

    if (mod && lower === 'z') { e.preventDefault(); doUndo(); return; }
    if (mod && lower === 'y') { e.preventDefault(); doRedo(); return; }
    if (mod && lower === 'h') { e.preventDefault(); setReplaceOpen(true); return; }
    if (mod && lower === 'a') {
      e.preventDefault();
      setAnchor({ r: 0, c: 0 });
      setActive({ r: visibleRows.length - 1, c: editableCols.length - 1 });
      return;
    }
    if (mod && lower === 'c') {
      e.preventDefault();
      const lines: string[] = [];
      for (let r = bounds.r1; r <= bounds.r2; r++) {
        const vals: string[] = [];
        for (let c = bounds.c1; c <= bounds.c2; c++) vals.push(getCellVal(visibleRows[r], editableCols[c].key));
        lines.push(vals.join('\t'));
      }
      navigator.clipboard?.writeText(lines.join('\n')).catch(() => {});
      showToast(`${(bounds.r2 - bounds.r1 + 1) * (bounds.c2 - bounds.c1 + 1)}セルをコピー`);
      return;
    }
    // Excel Ctrl+D (Fill Down)
    if (mod && lower === 'd' && !ripping) {
      e.preventDefault();
      const srcRowIdx = bounds.r1 === bounds.r2 ? bounds.r1 - 1 : bounds.r1;
      if (srcRowIdx < 0 || !visibleRows[srcRowIdx]) return;
      let count = 0;
      updateCells((row, rIdx) => {
        if (bounds.r1 === bounds.r2 ? rIdx !== bounds.r1 : rIdx <= bounds.r1 || rIdx > bounds.r2) return;
        for (let c = bounds.c1; c <= bounds.c2; c++) {
          const col = editableCols[c];
          if (!col || col.readOnly) continue;
          (row as unknown as Record<string, unknown>)[col.key] = getCellVal(visibleRows[srcRowIdx], col.key);
          count++;
        }
      });
      if (count > 0) showToast(`上セルの値を下へコピー（Ctrl+D · ${count}セル）`, 'accurate');
      return;
    }
    // Excel Ctrl+R (Fill Right)
    if (mod && lower === 'r' && !ripping) {
      e.preventDefault();
      const srcColIdx = bounds.c1 === bounds.c2 ? bounds.c1 - 1 : bounds.c1;
      if (srcColIdx < 0 || !editableCols[srcColIdx]) return;
      let count = 0;
      updateCells((row, rIdx) => {
        if (rIdx < bounds.r1 || rIdx > bounds.r2) return;
        const srcVal = getCellVal(row, editableCols[srcColIdx].key);
        for (let c = bounds.c1; c <= bounds.c2; c++) {
          if (bounds.c1 !== bounds.c2 && c === bounds.c1) continue;
          const col = editableCols[c];
          if (!col || col.readOnly) continue;
          (row as unknown as Record<string, unknown>)[col.key] = srcVal;
          count++;
        }
      });
      if (count > 0) showToast(`左セルの値を右へコピー（Ctrl+R · ${count}セル）`, 'accurate');
      return;
    }

    const move = (dr: number, dc: number, extend: boolean) => {
      const nr = Math.max(0, Math.min(visibleRows.length - 1, active.r + dr));
      const nc = Math.max(0, Math.min(editableCols.length - 1, active.c + dc));
      setActive({ r: nr, c: nc });
      if (!extend) setAnchor({ r: nr, c: nc });
    };

    if (e.key === 'ArrowUp') { e.preventDefault(); move(-1, 0, e.shiftKey); return; }
    if (e.key === 'ArrowDown') { e.preventDefault(); move(1, 0, e.shiftKey); return; }
    if (e.key === 'ArrowLeft') { e.preventDefault(); move(0, -1, e.shiftKey); return; }
    if (e.key === 'ArrowRight') { e.preventDefault(); move(0, 1, e.shiftKey); return; }
    if (e.key === 'Tab') { e.preventDefault(); move(0, e.shiftKey ? -1 : 1, false); return; }
    if (e.key === 'Enter' || e.key === 'F2') {
      e.preventDefault();
      const col = editableCols[active.c];
      if (!col || col.readOnly || ripping) return;
      const orig = getCellVal(visibleRows[active.r], col.key);
      setEditing({ r: active.r, c: active.c, original: orig, value: orig });
      return;
    }
    if ((e.key === 'Delete' || e.key === 'Backspace') && !ripping) {
      e.preventDefault();
      updateCells((row, rIdx) => {
        if (rIdx < bounds.r1 || rIdx > bounds.r2) return;
        for (let c = bounds.c1; c <= bounds.c2; c++) {
          const col = editableCols[c];
          if (!col || col.readOnly) continue;
          (row as unknown as Record<string, unknown>)[col.key] = '';
        }
      });
      return;
    }
    if (!mod && !e.altKey && e.key.length === 1 && !ripping) {
      const col = editableCols[active.c];
      if (!col || col.readOnly) return;
      e.preventDefault();
      const orig = getCellVal(visibleRows[active.r], col.key);
      setEditing({ r: active.r, c: active.c, original: orig, value: e.key });
    }
  };

  const commitCellEdit = (val: string, dr: number, dc: number, applyToSelection = false) => {
    if (!editing) return;
    const { r, c, original } = editing;
    setEditing(null);

    if (applyToSelection) {
      let applied = 0;
      updateCells((row, rIdx) => {
        if (rIdx < bounds.r1 || rIdx > bounds.r2) return;
        for (let ci = bounds.c1; ci <= bounds.c2; ci++) {
          const col = editableCols[ci];
          if (!col || col.readOnly) continue;
          (row as unknown as Record<string, unknown>)[col.key] = val;
          applied++;
        }
      });
      if (applied > 1) showToast(`選択中の ${applied} セルへ一括適用しました（Ctrl+Enter）`, 'accurate');
    } else if (val !== original) {
      const col = editableCols[c];
      if (col && !col.readOnly) {
        updateCells((row, rIdx) => {
          if (rIdx === r) (row as unknown as Record<string, unknown>)[col.key] = val;
        });
      }
    }

    if (dr !== 0 || dc !== 0) {
      const nr = Math.max(0, Math.min(visibleRows.length - 1, r + dr));
      const nc = Math.max(0, Math.min(editableCols.length - 1, c + dc));
      setActive({ r: nr, c: nc });
      setAnchor({ r: nr, c: nc });
    }
    gridWrapRef.current?.focus({ preventScroll: true });
  };

  // Real Audition Playback: local file (STE or already-ripped CD track) OR direct CD read preview!
  const handleTogglePlay = async (row: CdTrackRow | SteTrack) => {
    const audio = audioRef.current;
    if (!audio) return;

    if (playingTrack?.id === row.id) {
      if (audio.paused) {
        audio.play().catch(() => {});
        setIsPaused(false);
      } else {
        audio.pause();
        setIsPaused(true);
      }
      return;
    }

    // 1. STE mode: play real local file
    if ('filePath' in row) {
      const src = audioFileToSrc(row.filePath);
      audio.src = src;
      audio.volume = playVol;
      audio.play().catch((err) => showToast(`再生できません: ${String(err)}`, 'fault'));
      setPlayingTrack({
        id: row.id,
        title: `${row.num} · ${row.title}`,
        artist: row.artist,
        source: 'local',
        sourceLabel: 'ローカル再生',
      });
      setIsPaused(false);
      return;
    }

    // 2. CD mode: if already ripped / existing on disk, play local FLAC instantly!
    if (row.outputPath) {
      const src = audioFileToSrc(row.outputPath);
      audio.src = src;
      audio.volume = playVol;
      audio.play().catch((err) => showToast(`ローカル再生エラー: ${String(err)}`, 'fault'));
      setPlayingTrack({
        id: row.id,
        title: `${row.num} · ${row.title}`,
        artist: row.artist,
        source: 'local',
        sourceLabel: 'ローカルFLAC再生',
      });
      setIsPaused(false);
      return;
    }

    // 3. CD mode (before rip): stream full track in real-time via localhost HTTP WAV server (instant start, full length, seekable!)
    if (ripping) {
      showToast('リッピング中はCD直接試聴できません（完了済みの曲は再生可能）', 'retry');
      return;
    }
    if (!toc || row.lengthSectors === 0) {
      showToast('CDドライブが読み込まれていません', 'retry');
      return;
    }

    setPreviewLoadingId(row.id);
    setStatusMsg(`Track ${row.num} をCDからリアルタイム再生開始中...`);
    try {
      const streamUrl = await getCdStreamUrl({
        driveLetter: toc.driveLetter,
        startLba: row.startLba,
        lengthSectors: row.lengthSectors,
      });
      audio.src = streamUrl;
      audio.volume = playVol;
      setPlayCur(0);
      setPlayDur(parseDurationSec(row.duration));
      setPlayingTrack({
        id: row.id,
        title: `${row.num} · ${row.title}`,
        artist: row.artist,
        source: 'cd',
        sourceLabel: 'CD直接ストリーム再生',
      });
      setIsPaused(false);
      await audio.play();
      setStatusMsg(`CD直接再生中: Track ${row.num} · ${row.title}`);
    } catch (err) {
      showToast(`CD直接再生エラー: ${String(err)}`, 'fault');
      setStatusMsg(String(err));
    } finally {
      setPreviewLoadingId(null);
    }
  };

  // Previous / Next track navigation in the audition player
  const handlePlayAdjacent = (delta: -1 | 1) => {
    if (!playingTrack || visibleRows.length === 0) return;
    const curIdx = visibleRows.findIndex((r) => r.id === playingTrack.id);
    if (curIdx < 0) return;
    const nextIdx = curIdx + delta;
    if (nextIdx < 0 || nextIdx >= visibleRows.length) {
      if (delta > 0) setIsPaused(true);
      return;
    }
    handleTogglePlay(visibleRows[nextIdx]);
  };

  // 1-Click Japanese CDDB / STE text cleaners
  const handleCleanText = (kind: 'all' | 'halfwidth' | 'feat' | 'wave' | 'inst' | 'titlecase') => {
    setCleanMenuOpen(false);
    const fn =
      kind === 'all'
        ? cleanJapaneseCddbAll
        : kind === 'halfwidth'
        ? toHalfWidth
        : kind === 'feat'
        ? cleanFeatNotation
        : kind === 'wave'
        ? cleanWaveDashAndSpaces
        : kind === 'inst'
        ? cleanInstrumentalBrackets
        : toTitleCaseEn;
    const labelMap: Record<typeof kind, string> = {
      all: 'おまかせ一括表記クリーニング',
      halfwidth: '全角英数・スペースを半角に統一',
      feat: 'feat. 表記を統一',
      wave: '波ダッシュ(〜)・余白を整理',
      inst: 'Instrumental / Off Vocal 括弧を統一',
      titlecase: '英語 Title Case へ整形',
    };

    let changed = 0;
    pushHistory();
    if (mode === 'cd') {
      setCdAlbum((prev) => {
        const na = fn(prev.album);
        const naa = fn(prev.albumArtist);
        if (na !== prev.album) changed++;
        if (naa !== prev.albumArtist) changed++;
        return { ...prev, album: na, albumArtist: naa };
      });
    }
    const targetFields =
      kind === 'titlecase'
        ? (['title', 'artist', 'composer'] as const)
        : (['title', 'artist', 'composer', 'titleSort', 'comment', 'publisher', 'lyricist', 'arranger', 'grouping'] as const);
    updateCells((row) => {
      targetFields.forEach((k) => {
        const cur = row[k] || '';
        const conv = fn(cur);
        if (conv !== cur) {
          row[k] = conv;
          changed++;
        }
      });
      if (mode === 'ste' && 'album' in row) {
        const st = row as SteTrack;
        const na = fn(st.album);
        const naa = fn(st.albumArtist);
        if (na !== st.album) {
          st.album = na;
          changed++;
        }
        if (naa !== st.albumArtist) {
          st.albumArtist = naa;
          changed++;
        }
      }
    }, false);
    showToast(
      changed > 0 ? `${labelMap[kind]}（${changed}箇所修正）` : '修正対象の文字列はありませんでした',
      changed > 0 ? 'accurate' : 'laser'
    );
  };

  // Batch fetch lyrics via free open LRCLIB API (supports plain & synced .lrc)
  const handleFetchLyrics = async () => {
    if (lyricsFetching || visibleRows.length === 0) return;
    const items: LyricsQueryItem[] = visibleRows
      .filter((r) => r.title.trim() && !/^Track \d+$/i.test(r.title.trim()))
      .map((r) => ({
        id: r.id,
        title: r.title.trim(),
        artist: (r.artist || inspectorAlbum.albumArtist).trim(),
        album: ('album' in r ? r.album : cdAlbum.album).trim(),
        durationSec: parseDurationSec(r.duration),
      }));
    if (items.length === 0) {
      showToast('歌詞検索対象の曲名がありません', 'retry');
      return;
    }

    setLyricsFetching(true);
    setStatusMsg(`LRCLIB から歌詞を一括検索中 (${items.length}曲)...`);
    try {
      const results = await fetchLyricsBatch({ items, preferSynced: optLyricsSynced });
      const hits = results.filter((r) => r.lyrics && r.lyrics.trim().length > 0);
      if (hits.length === 0) {
        setStatusMsg('LRCLIB で一致する歌詞が見つかりませんでした');
        showToast('一致する歌詞が見つかりませんでした', 'retry');
        return;
      }
      const map = new Map(hits.map((h) => [h.id, h]));
      pushHistory();
      updateCells((row) => {
        const hit = map.get(row.id);
        if (hit?.lyrics) row.lyrics = hit.lyrics;
      }, false);
      // Automatically show the Lyrics column so the user can inspect results right away
      setVisibleCols((prev) => (prev.lyrics ? prev : { ...prev, lyrics: true }));
      const syncedCount = hits.filter((h) => h.synced).length;
      const suffix = syncedCount > 0 ? `（うち同期歌詞 ${syncedCount}曲）` : '';
      const msg = `${hits.length} / ${items.length} 曲の歌詞を取得しました${suffix}`;
      setStatusMsg(msg);
      showToast(msg, 'accurate');
    } catch (err) {
      showToast(`歌詞取得エラー: ${String(err)}`, 'fault');
    } finally {
      setLyricsFetching(false);
    }
  };

  // Multi-disc manual arming helper (carry album metadata & cover art to Disc N+1)
  const handleArmNextDisc = async () => {
    const { cur, total } = parseDiscNumbers(cdAlbum.disc);
    const nextTotal = Math.max(total, cur + 1);
    const nextDisc = cur + 1;
    setPendingMultiDisc({
      nextDisc,
      totalDiscs: nextTotal,
      album: cdAlbum.album,
      albumArtist: cdAlbum.albumArtist,
      artistSort: cdAlbum.artistSort,
      albumSort: cdAlbum.albumSort,
      year: cdAlbum.year,
      genre: cdAlbum.genre,
      catalog: cdAlbum.catalog,
      coverUrl: cdCoverUrl,
      coverMeta: cdCoverMeta,
    });
    if (selectedDrive) {
      ejectOpticalDrive(selectedDrive).catch(() => {});
    }
    showToast(`Disc ${nextDisc}/${nextTotal} への引継ぎを待機中（次のCDを挿入してください）`, 'accurate');
  };

  // Optional manual ReplayGain calculation for STE FLAC files (never runs automatically!)
  const handleApplySteReplayGain = async () => {
    const flacPaths = visibleSteRows
      .filter((r) => r.filePath.toLowerCase().endsWith('.flac'))
      .map((r) => r.filePath);
    if (flacPaths.length === 0) {
      showToast('対象の FLAC ファイルがありません', 'retry');
      return;
    }
    setSteApplyingRg(true);
    setStatusMsg(`metaflac で ReplayGain タグを計算中 (${flacPaths.length}曲・音声PCM無改変)...`);
    try {
      const cnt = await applyReplayGainFlac(flacPaths);
      const msg = `${cnt} 曲の FLAC に ReplayGain タグを付与しました（音声本体は無改変）`;
      setStatusMsg(msg);
      showToast(msg, 'accurate');
    } catch (err) {
      showToast(String(err), 'fault');
    } finally {
      setSteApplyingRg(false);
    }
  };

  // Open STE Tag -> Folder Hierarchy Organize Modal
  const handleOpenOrganizeModal = () => {
    setOrganizeBaseDir((prev) => prev || outputBaseDir || steFolder);
    setOrganizePattern((prev) => prev || pathPattern);
    setOrganizeModalOpen(true);
  };

  const organizePlanPreview = useMemo(() => {
    const base = (organizeBaseDir || outputBaseDir || '').trim();
    const pat = (organizePattern || pathPattern || '%ALBUMARTIST%\\%ALBUM%\\%TRACK% - %TITLE%').trim();
    return visibleSteRows.map((tr) => {
      const ext = tr.filePath.split('.').pop() || 'flac';
      const targetPath = base
        ? buildFormattedTrackPath({
            baseDir: base,
            pattern: pat,
            extension: ext,
            albumArtist: tr.albumArtist || tr.artist || 'Unknown Artist',
            album: tr.album || 'Unknown Album',
            year: tr.year || '',
            disc: tr.disc || '1/1',
            multiDiscMode: optMultiDiscMode,
            trackNum: tr.num || '01',
            title: tr.title || tr.filename.replace(/\.[^.]+$/, ''),
          })
        : tr.filePath;
      return {
        id: tr.id,
        originalPath: tr.filePath,
        targetPath,
        changed: tr.filePath.toLowerCase() !== targetPath.toLowerCase(),
      };
    });
  }, [visibleSteRows, organizeBaseDir, organizePattern, outputBaseDir, pathPattern, optMultiDiscMode]);

  const handleRunOrganize = async () => {
    const targets = organizePlanPreview.filter((p) => p.changed);
    if (targets.length === 0) {
      showToast('移動が必要なファイルはありません（すべて規則通りのパスです）', 'laser');
      return;
    }
    setOrganizing(true);
    setStatusMsg(`タグ情報から ${targets.length} ファイルをフォルダ整理中...`);
    try {
      const res = await organizeFilesByTags({
        items: targets.map((t) => ({ id: t.id, originalPath: t.originalPath, targetPath: t.targetPath })),
        moveSidecars: organizeMoveSidecars,
        removeEmptyDirs: organizeRemoveEmpty,
      });
      const resMap = new Map(res.results.map((r) => [r.id, r]));
      const updateList = (list: SteTrack[]) =>
        list.map((tr) => {
          const hit = resMap.get(tr.id);
          if (!hit || !hit.ok) return tr;
          const parts = hit.newPath.split(/[\\/]/);
          const newFname = parts.pop() || tr.filename;
          const newFolder = parts.join('\\');
          return { ...tr, filePath: hit.newPath, folder: newFolder, filename: newFname };
        });
      setSteTracks((prev) => updateList(prev));
      setSteBaseline((prev) => updateList(prev));
      if (organizeBaseDir) setSteFolder(organizeBaseDir);
      setOrganizeModalOpen(false);
      const sideMsg = res.sidecarsMoved > 0 ? ` · 関連ファイル ${res.sidecarsMoved}件` : '';
      const dirMsg = res.removedDirs > 0 ? ` · 空フォルダ ${res.removedDirs}件削除` : '';
      const msg = `${res.movedCount} ファイルをフォルダ整理しました${sideMsg}${dirMsg}`;
      setStatusMsg(msg);
      showToast(msg, 'accurate');
    } catch (err) {
      showToast(`フォルダ整理失敗: ${String(err)}`, 'fault');
    } finally {
      setOrganizing(false);
    }
  };

  const handleRenumber = () => {
    updateCells((row, i) => {
      row.num = String(i + 1).padStart(2, '0');
    });
    showToast('トラック番号を 01〜 連番で振り直しました');
  };

  const handleAutoSort = async () => {
    if (sortGenerating) return;
    const items: SortReadingItem[] = [];
    if (inspectorAlbum.albumArtist.trim()) {
      items.push({ id: '__artist__', text: inspectorAlbum.albumArtist.trim(), kind: 'artist' });
    }
    if (inspectorAlbum.album.trim()) {
      items.push({ id: '__album__', text: inspectorAlbum.album.trim(), kind: 'album' });
    }
    visibleRows.forEach((row) => {
      if (row.title.trim()) {
        items.push({ id: row.id, text: row.title.trim(), kind: 'title' });
      }
    });
    if (items.length === 0) {
      showToast('読みを生成する項目がありません', 'retry');
      return;
    }

    setSortGenerating(true);
    setStatusMsg('MS-IME / Wikipedia から読み(Sortタグ)を生成中...');
    try {
      const results = await generateSortReadings({
        items,
        script: optSortScript,
        useWikipedia: optSortUseWiki,
      });
      const map = new Map(results.map((r) => [r.id, r]));
      const wikiCount = results.filter((r) => r.source === 'wikipedia').length;
      const imeCount = results.filter((r) => r.source === 'msime').length;

      pushHistory();
      const aRes = map.get('__artist__');
      const alRes = map.get('__album__');
      if (aRes?.reading) updateInspectorField('artistSort', aRes.reading);
      if (alRes?.reading) updateInspectorField('albumSort', alRes.reading);

      updateCells((row) => {
        const hit = map.get(row.id);
        if (hit?.reading) row.titleSort = hit.reading;
      }, false);

      const scriptLabel = optSortScript === 'katakana' ? 'カタカナ' : 'ひらがな';
      const detailParts: string[] = [];
      if (wikiCount > 0) detailParts.push(`Wikipedia ${wikiCount}件`);
      if (imeCount > 0) detailParts.push(`MS-IME ${imeCount}件`);
      const detail = detailParts.length > 0 ? ` (${detailParts.join(' · ')})` : '';
      const msg = `Sort(読み)を${scriptLabel}で自動生成しました${detail}`;
      setStatusMsg(msg);
      showToast(msg, 'accurate');
    } catch (err) {
      // Fallback to rule-based sort key if backend call fails
      pushHistory();
      updateInspectorField('artistSort', guessSortKey(inspectorAlbum.albumArtist));
      updateInspectorField('albumSort', guessSortKey(inspectorAlbum.album));
      updateCells((row) => {
        if (!row.titleSort) row.titleSort = guessSortKey(row.title);
      }, false);
      showToast(`簡易Sort生成を適用しました (${String(err)})`, 'retry');
    } finally {
      setSortGenerating(false);
    }
  };

  const handleDoReplace = () => {
    if (!findText) return;
    let hits = 0;
    const keys: ColKey[] =
      replaceScope === 'all'
        ? editableCols.filter((c) => !c.readOnly && c.key !== 'num').map((c) => c.key)
        : [replaceScope];
    updateCells((row) => {
      keys.forEach((k) => {
        const cur = getCellVal(row, k);
        if (cur.includes(findText)) {
          (row as unknown as Record<string, unknown>)[k] = cur.split(findText).join(replaceText);
          hits++;
        }
      });
    });
    showToast(hits > 0 ? `${hits}箇所を一括置換しました` : '一致する文字列がありませんでした');
  };

  // Manual search (iTunes JP + MusicBrainz)
  const runManualSearch = async () => {
    if (!manualQuery.trim()) return;
    setManualLoading(true);
    try {
      const list = await searchCdMetadata(manualQuery.trim());
      setManualResults(list);
    } catch (err) {
      showToast(`検索失敗: ${String(err)}`, 'fault');
    } finally {
      setManualLoading(false);
    }
  };

  // Cover search modal (In-App Web Image Search tab + Music DB tab + direct URL import)
  const runCoverSearch = async (tab: 'web' | 'db', queryText: string, includeMb: boolean) => {
    setCoverLoading(true);
    setCoverCandidates([]);
    try {
      const q = queryText.trim() || `${inspectorAlbum.albumArtist} ${inspectorAlbum.album}`.trim();
      const cands =
        tab === 'web'
          ? await searchWebCovers(q)
          : await searchAlbumCovers(
              includeMb ? inspectorAlbum.album : q,
              includeMb ? inspectorAlbum.albumArtist : '',
              includeMb && mode === 'cd' ? cdAlbum.releaseId || null : null,
              includeMb && mode === 'cd' ? cdAlbum.releaseGroupId || null : null
            );
      setCoverCandidates(cands);
    } catch (err) {
      showToast(`ジャケット検索失敗: ${String(err)}`, 'fault');
    } finally {
      setCoverLoading(false);
    }
  };

  const openCoverSearch = async (initialTab: 'web' | 'db' = 'web') => {
    const initialQ = `${inspectorAlbum.albumArtist} ${inspectorAlbum.album}`.trim();
    setCoverModalTab(initialTab);
    setCoverQuery(initialQ);
    setCoverDirectUrl('');
    setCoverModalOpen(true);
    await runCoverSearch(initialTab, initialQ, initialTab === 'db');
  };

  const applyCoverFromUrl = async (url: string, sourceLabel: string, fallbackUrl?: string | null) => {
    const trimmed = url.trim();
    if (!trimmed) return;
    setCoverApplying(true);
    try {
      const res = await fetchCoverResized(trimmed, optCoverMaxDim, fallbackUrl);
      const info = `${res.width}×${res.height} · ${sourceLabel}`;
      if (mode === 'cd') {
        setCdCoverUrl(res.dataUrl);
        setCdCoverMeta(info);
      } else if (activeSteRow) {
        const folder = activeSteRow.folder;
        setSteTracks((prev) =>
          prev.map((t) =>
            t.folder === folder ? { ...t, coverDataUrl: res.dataUrl, coverInfo: info, coverChanged: true } : t
          )
        );
      }
      setCoverModalOpen(false);
      showToast(`ジャケットを取り込みました (${res.width}×${res.height} · ${sourceLabel})`, 'accurate');
    } catch (err) {
      showToast(String(err), 'fault');
    } finally {
      setCoverApplying(false);
    }
  };

  const openGoogleImageSearch = async (customTerm?: string) => {
    const q = (customTerm ?? `${inspectorAlbum.albumArtist} ${inspectorAlbum.album}`).trim();
    const searchTerm = q ? `${q} ジャケット` : 'CD アルバム ジャケット';
    const url = `https://www.google.com/search?tbm=isch&q=${encodeURIComponent(searchTerm)}`;
    try {
      await openExternalUrl(url);
      showToast('ブラウザでGoogle画像検索を開きました（画像をコピーして Ctrl+V でも貼付できます）', 'accurate');
    } catch (err) {
      showToast(String(err), 'fault');
    }
  };

  // Active cover display
  const activeCoverUrl = mode === 'cd' ? cdCoverUrl : activeSteRow?.coverDataUrl || null;
  const activeCoverMeta = mode === 'cd' ? cdCoverMeta : activeSteRow?.coverInfo || '未設定（ドロップ/Ctrl+V可）';

  // Path preview & quick stats
  const sampleTrack = visibleRows[active.r] || visibleRows[0];
  const existingOrDoneCount = useMemo(
    () => cdTracks.filter((t) => t.status === 'done' || t.status === 'existing' || t.status === 'skipped').length,
    [cdTracks]
  );
  const unfinishedCount = cdTracks.length - existingOrDoneCount;
  const hasSteMp3 = useMemo(
    () =>
      steTracks.some((t) => {
        const lower = t.filePath.toLowerCase();
        return lower.endsWith('.mp3') || lower.endsWith('.wav') || lower.endsWith('.aiff') || lower.endsWith('.aif');
      }),
    [steTracks]
  );
  const cdExt = (activeCodec?.extension || 'flac').toLowerCase();
  const isCdId3Format = cdExt === 'mp3' || cdExt === 'wav' || cdExt === 'aiff' || cdExt === 'aif';
  const cdTargetTagFamily = resolveTagFamilyForExtension(cdExt, steId3Version);
  const activeTagFamily =
    mode === 'cd'
      ? cdTargetTagFamily
      : activeSteRow
      ? detectTagFamilyFromFormat(activeSteRow.tagFormat, activeSteRow.filePath)
      : 'vorbis';
  const activeTagMeta = TAG_FAMILY_INFO[activeTagFamily];
  const cdAudioSpecText = describeCdAudioSpec(activeCodec);
  const pathPreviewText = useMemo(() => {
    if (!sampleTrack) return '—';
    if (mode === 'ste' && 'filePath' in sampleTrack) return sampleTrack.filePath;
    return buildFormattedTrackPath({
      baseDir: outputBaseDir,
      pattern: pathPattern,
      extension: activeCodec?.extension || 'flac',
      albumArtist: cdAlbum.albumArtist,
      album: cdAlbum.album,
      year: cdAlbum.year,
      disc: cdAlbum.disc,
      multiDiscMode: optMultiDiscMode,
      trackNum: sampleTrack.num,
      title: sampleTrack.title,
    });
  }, [sampleTrack, mode, activeCodec, outputBaseDir, pathPattern, cdAlbum, optMultiDiscMode]);

  // Formula bar values
  const activeCol = editableCols[active.c];
  const activeRow = visibleRows[active.r];
  const formulaAddr = activeCol
    ? bounds.r1 === bounds.r2 && bounds.c1 === bounds.c2
      ? `${activeCol.letter}${active.r + 1}`
      : `${editableCols[bounds.c1]?.letter}${bounds.r1 + 1}:${editableCols[bounds.c2]?.letter}${bounds.r2 + 1}`
    : '—';
  const formulaValue = editing ? editing.value : activeRow && activeCol ? getCellVal(activeRow, activeCol.key) : '';

  // Footer totals
  const selectedRows = visibleRows.filter((r) => ('checked' in r ? r.checked !== false : true));
  const totalSec = selectedRows.reduce((s, r) => s + parseDurationSec(r.duration), 0);
  const activeDriveObj = drives.find((d) => d.letter === selectedDrive);

  return (
    <div
      className="ds-root h-screen w-screen flex flex-col overflow-hidden"
      data-theme={theme}
      style={{ background: 'var(--chassis)', color: 'var(--ink-primary)' }}
    >
      {/* Hidden real HTML5 Audio element for local & real-time CD streaming playback */}
      <audio
        ref={audioRef}
        onTimeUpdate={() => setPlayCur(audioRef.current?.currentTime || 0)}
        onLoadedMetadata={() => {
          const d = audioRef.current?.duration;
          if (d && Number.isFinite(d) && d > 0) setPlayDur(d);
        }}
        onEnded={() => {
          if (playAutoNext) handlePlayAdjacent(1);
          else setIsPaused(true);
        }}
      />

      {/* =========================================================
          1. TOP BAR (42px): APP + 2-MODE SWITCH + DRIVE / FOLDER
          ========================================================= */}
      <header
        className="h-[42px] shrink-0 flex items-center justify-between px-3 border-b select-none gap-2"
        style={{ background: 'var(--mica-bar)', borderColor: 'var(--hairline)' }}
      >
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="flex items-center gap-1.5 shrink-0">
            <img
              src="/icon.png"
              alt="DiscSheet"
              className="w-5 h-5 rounded-[4px] block shrink-0"
              draggable={false}
            />
            <span className="text-[13px] font-semibold tracking-tight">DiscSheet</span>
            <button
              className="text-[10.5px] ds-mono px-1.5 py-0.5 rounded border cursor-pointer transition-colors hover:border-[var(--laser)]"
              style={{
                background: 'var(--tray-inset)',
                borderColor: 'var(--hairline)',
                color: 'var(--ink-tertiary)',
              }}
              title="バージョン情報・アップデート確認"
              onClick={() => {
                setUpdateModalOpen(true);
                if (!updateInfo && !updateChecking) {
                  runUpdateCheck(true);
                }
              }}
            >
              v{appVersion}
            </button>
          </div>

          <div role="tablist" className="ds-seg shrink-0">
            <button
              role="tab"
              className="ds-seg-btn"
              aria-selected={mode === 'cd'}
              onClick={() => { setMode('cd'); setEditing(null); setColMenuOpen(false); setActive({ r: 0, c: 1 }); setAnchor({ r: 0, c: 1 }); }}
            >
              <span>CDリッピング</span>
            </button>
            <button
              role="tab"
              className="ds-seg-btn"
              aria-selected={mode === 'ste'}
              onClick={() => { setMode('ste'); setEditing(null); setColMenuOpen(false); setActive({ r: 0, c: 1 }); setAnchor({ r: 0, c: 1 }); }}
            >
              <span>フォルダタグ編集</span>
              {steDirtyStats.dirtyRows > 0 && (
                <span className="text-[10.5px] ds-mono px-1.5 rounded-full" style={{ background: 'var(--retry-soft)', color: 'var(--retry)' }}>
                  {steDirtyStats.dirtyRows}
                </span>
              )}
            </button>
          </div>

          <div className="h-4 w-px shrink-0 hidden md:block" style={{ background: 'var(--hairline)' }} />

          {mode === 'cd' ? (
            <div className="flex items-center gap-1.5 min-w-0">
              <select
                className="ds-select ds-mono max-w-[320px] truncate"
                value={selectedDrive}
                onChange={(e) => {
                  setSelectedDrive(e.target.value);
                  scanDrive(e.target.value);
                }}
              >
                {drives.length === 0 ? (
                  <option value="">
                    {cdPhase === 'detecting_drives'
                      ? '光学ドライブを確認中...'
                      : '光学ドライブ未検出（CDドライブを接続して再読込）'}
                  </option>
                ) : (
                  drives.map((d) => (
                    <option key={d.letter} value={d.letter}>
                      {d.letter}\ {d.label}{d.firmware ? ` [FW ${d.firmware}]` : ''}{' '}
                      {d.hasAudioCd
                        ? `(${d.trackCount}曲)`
                        : d.currentMedia && d.currentMedia !== 'メディア未挿入'
                        ? `(${d.currentMedia})`
                        : '(空)'}
                    </option>
                  ))
                )}
              </select>
              <button
                className="ds-btn ds-btn-subtle text-xs gap-1.5"
                onClick={() => (selectedDrive ? scanDrive(selectedDrive) : refreshEnvironment())}
                disabled={cdLoading}
              >
                {cdLoading && <span className="ds-spinner" />}
                <span>{cdLoading ? '取得中...' : '再読込'}</span>
              </button>
              <button
                className="ds-btn text-xs hidden md:inline-flex"
                disabled={!selectedDrive}
                onClick={() => openDiscInspector()}
                title="挿入中ディスクの素性（CD/DVD/BD判別・セッション/データトラック構造・Pre-emphasis・CD-TEXT・MCN/UPC・CD-R製造元ATIP・ボリューム内容）を検査します"
              >
                <span>ディスク素性</span>
              </button>
              <button
                className="ds-btn text-xs hidden md:inline-flex"
                disabled={!activeDriveObj}
                onClick={() => setDriveModalOpen(true)}
                title="光学ドライブの詳細ハードウェア情報（ファームウェア・キャッシュ・最大速度・C2/Accurate Stream・Offset）を表示"
              >
                <span>ドライブ詳細</span>
              </button>
              <button
                className="ds-btn text-xs hidden lg:inline-flex"
                disabled={!selectedDrive}
                onClick={async () => {
                  try {
                    await ejectOpticalDrive(selectedDrive);
                    showToast(`${selectedDrive}\\ トレイを排出しました`);
                  } catch (e) {
                    showToast(String(e), 'fault');
                  }
                }}
              >
                <span>イジェクト</span>
              </button>
            </div>
          ) : (
            <div className="flex items-center gap-1.5 min-w-0">
              <button className="ds-btn ds-btn-subtle text-xs" onClick={handleOpenSteFolder}>
                <span>フォルダを開く...</span>
              </button>
              {steFolder && (
                <span className="text-[11.5px] ds-mono truncate max-w-[340px]" style={{ color: 'var(--ink-secondary)' }} title={steFolder}>
                  {steFolder}
                </span>
              )}
            </div>
          )}
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {updateInfo?.hasUpdate && (
            <button
              className="ds-btn text-xs gap-1 px-2.5 font-medium"
              style={{
                background: 'var(--accurate-soft)',
                color: 'var(--accurate)',
                borderColor: 'var(--accurate)',
              }}
              onClick={() => setUpdateModalOpen(true)}
              title={`新しいバージョン v${updateInfo.latestVersion} が利用可能です`}
            >
              <span>↑</span>
              <span className="ds-mono">v{updateInfo.latestVersion}</span>
              <span>更新</span>
            </button>
          )}
          <button
            className="ds-btn w-8 px-0"
            onClick={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
            title="ライト / ダーク切替"
          >
            {theme === 'dark' ? '☀' : '☾'}
          </button>
          <button className="ds-btn gap-1.5" onClick={() => setSettingsOpen(true)}>
            <span>設定・プラグイン</span>
          </button>
        </div>
      </header>

      {/* =========================================================
          2. MODE-SPECIFIC COMMAND RIBBON (50px)
          ========================================================= */}
      {mode === 'cd' ? (
        <div
          className="min-h-[50px] shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 border-b"
          style={{ background: 'var(--chassis)', borderColor: 'var(--hairline)' }}
        >
          <div className="flex flex-wrap items-center gap-2 min-w-0">
            <span className="text-[11.5px] font-medium shrink-0" style={{ color: 'var(--ink-tertiary)' }}>
              CDDB候補:
            </span>
            {cdPhase === 'detecting_drives' ? (
              <span className="inline-flex items-center gap-1.5 text-[11.5px] ds-mono" style={{ color: 'var(--laser)' }}>
                <span className="ds-spinner" />
                <span>光学ドライブを確認中...</span>
              </span>
            ) : cdPhase === 'reading_toc' ? (
              <span className="inline-flex items-center gap-1.5 text-[11.5px] ds-mono" style={{ color: 'var(--laser)' }}>
                <span className="ds-spinner" />
                <span>CDのTOCを読み込み中...</span>
              </span>
            ) : cdPhase === 'looking_up_cddb' ? (
              <span className="inline-flex items-center gap-1.5 text-[11.5px] ds-mono" style={{ color: 'var(--laser)' }}>
                <span className="ds-spinner" />
                <span>CDDB照合中 (MusicBrainz / freedb / GnuDB)...</span>
              </span>
            ) : dbCandidates.length > 0 ? (
              <div role="tablist" className="ds-seg">
                {dbCandidates.map((cand, idx) => (
                  <button
                    key={`${cand.source}_${idx}`}
                    role="tab"
                    className="ds-seg-btn"
                    aria-selected={idx === activeCandIdx}
                    onClick={() => {
                      setActiveCandIdx(idx);
                      applyCandidate(cand, toc);
                    }}
                  >
                    <span
                      className="w-1.5 h-1.5 rounded-full"
                      style={{ background: cand.source === 'musicbrainz' ? 'var(--accurate)' : 'var(--retry)' }}
                    />
                    <span>{cand.sourceLabel}</span>
                  </button>
                ))}
              </div>
            ) : cdPhase === 'not_found' ? (
              <span className="inline-flex items-center gap-1.5 text-[11.5px] ds-mono" style={{ color: 'var(--retry)' }}>
                <span className="w-1.5 h-1.5 rounded-full" style={{ background: 'var(--retry)' }} />
                <span>TOC一致なし（手動検索で取得可）</span>
              </span>
            ) : cdPhase === 'error' ? (
              <span className="inline-flex items-center gap-1.5 text-[11.5px] ds-mono" style={{ color: 'var(--fault)' }}>
                <span className="w-1.5 h-1.5 rounded-full" style={{ background: 'var(--fault)' }} />
                <span>読込エラー</span>
              </span>
            ) : nonAudioMedia ? (
              <button
                className="inline-flex items-center gap-1.5 text-[11.5px] ds-mono cursor-pointer hover:underline"
                style={{ color: 'var(--retry)' }}
                onClick={() => openDiscInspector()}
                title="クリックしてディスク素性インスペクタを開く"
              >
                <span className="w-1.5 h-1.5 rounded-full" style={{ background: 'var(--retry)' }} />
                <span>
                  {nonAudioMedia.label}
                  {nonAudioMedia.volumeLabel ? `『${nonAudioMedia.volumeLabel}』` : ''}（非音楽CD）
                </span>
              </button>
            ) : (
              <span className="text-[11.5px] ds-mono" style={{ color: 'var(--ink-muted)' }}>
                CD未挿入
              </span>
            )}

            <button
              className="ds-btn ds-btn-subtle text-xs"
              onClick={() => {
                setManualQuery(cdAlbum.catalog || cdAlbum.album);
                setSearchModalOpen(true);
              }}
            >
              <span>規格品番 / iTunes検索</span>
            </button>
            {toc?.isMultisession && (
              <button
                className="h-[29px] px-2 rounded-md border inline-flex items-center gap-1.5 text-[11px] ds-mono cursor-pointer shrink-0"
                style={{
                  background: 'var(--accurate-soft)',
                  borderColor: 'var(--accurate)',
                  color: 'var(--accurate)',
                }}
                onClick={() => openDiscInspector()}
                title={`${toc.discTypeLabel || 'CD-Extra / マルチセッション'} を自動検知しました。Session 1 の音楽トラックのみを厳密な Lead-Out 範囲で読み込み、データトラックを安全に除外します（クリックでディスク素性インスペクタを表示）`}
              >
                <span>{toc.discTypeLabel || 'CD-Extra'}</span>
                <span className="opacity-80">
                  (S1:{toc.tracks.length}曲{(toc.dataTrackCount ?? 0) > 0 ? ` · データ${toc.dataTrackCount}除外` : ''})
                </span>
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            {existingOrDoneCount > 0 && unfinishedCount > 0 && !ripping && (
              <button
                className="ds-btn ds-btn-subtle text-xs"
                onClick={handleSelectUnfinished}
                title="既取得・完了済みの曲のチェックを外し、未完了トラックのみ選択します"
              >
                未完了のみ選択 ({unfinishedCount})
              </button>
            )}
            {(ripHistory.length > 0 || lastLogText) && (
              <button
                className="ds-btn ds-btn-subtle text-xs"
                onClick={() => {
                  if (ripHistory.length > 0 && !selectedHistoryId) {
                    setSelectedHistoryId(ripHistory[0].id);
                  }
                  setLogModalOpen(true);
                }}
                title="過去のリッピング結果・AccurateRip/Verifyステータス・ログを確認します（自動保存）"
              >
                履歴・ログ{ripHistory.length > 0 ? ` (${ripHistory.length})` : ''}
              </button>
            )}
            {lastOutputDir && (
              <button className="ds-btn ds-btn-subtle text-xs" onClick={() => openFolderInExplorer(lastOutputDir)}>
                出力先を開く
              </button>
            )}
            <select
              className="ds-select ds-mono h-[33px]"
              value={codecId}
              onChange={(e) => setCodecId(e.target.value)}
            >
              {encoders.map((enc) => (
                <option key={enc.id} value={enc.id} disabled={!enc.available}>
                  {enc.name} {enc.available ? '' : '（未配置）'}
                </option>
              ))}
            </select>
            {isCdId3Format ? (
              <select
                className="ds-select ds-mono h-[33px] text-[11.5px]"
                value={steId3Version === 'keep' ? 'id3v23' : steId3Version}
                onChange={(e) => setSteId3Version(e.target.value as 'id3v23' | 'id3v24')}
                title="取り込み時に書き込む ID3 タグバージョン"
              >
                <option value="id3v23">タグ: ID3v2.3 (推奨)</option>
                <option value="id3v24">タグ: ID3v2.4 (UTF-8)</option>
              </select>
            ) : (
              <span
                className="h-[33px] px-2.5 rounded-md border inline-flex items-center gap-1.5 text-[11.5px] ds-mono shrink-0"
                style={{
                  background: 'var(--tray-inset)',
                  borderColor: 'var(--hairline)',
                  color: 'var(--laser)',
                }}
                title={`${activeTagMeta.label} — ${activeTagMeta.summary}`}
              >
                <span style={{ color: 'var(--ink-tertiary)' }}>タグ:</span>
                <span>{activeTagMeta.shortLabel}</span>
              </span>
            )}
            <button
              className={`ds-btn ${ripping ? 'ds-btn-danger' : 'ds-btn-primary'}`}
              onClick={handleStartOrCancelRip}
              disabled={!ripping && cdTracks.length === 0}
            >
              <span>
                {ripping
                  ? '中止'
                  : existingOrDoneCount > 0 && unfinishedCount > 0
                  ? `${activeCodec?.shortName || 'FLAC'}で再開/取得`
                  : `${activeCodec?.shortName || 'FLAC'}でリッピング`}
              </span>
            </button>
          </div>
        </div>
      ) : (
        <div
          className="min-h-[50px] shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 border-b"
          style={{ background: 'var(--chassis)', borderColor: 'var(--hairline)' }}
        >
          <div className="flex flex-wrap items-center gap-2 min-w-0">
            <input
              type="text"
              className="ds-input w-52"
              placeholder="曲名・アーティスト・タグ形式で絞込"
              value={steSearch}
              onChange={(e) => setSteSearch(e.target.value)}
            />
            <button className="ds-btn ds-btn-subtle text-xs" disabled={steTracks.length === 0} onClick={() => setFnModalOpen(true)}>
              <span>ファイル名 ⇔ タグ変換</span>
            </button>
            <button
              className="ds-btn ds-btn-subtle text-xs"
              disabled={visibleSteRows.length === 0}
              onClick={handleOpenOrganizeModal}
              title="タグ情報から %ALBUMARTIST%\\%ALBUM%\\%TRACK% - %TITLE% のフォルダ階層へファイルを一括整理・移動（プレビュー確認付き）"
            >
              <span>フォルダ整理</span>
            </button>
            <button
              className="ds-btn ds-btn-subtle text-xs gap-1.5"
              disabled={visibleSteRows.length === 0 || steVerifying}
              onClick={handleVerifySteFiles}
              title="取り込み済みFLACファイルに対して flac -t（デコード＆MD5チェックサム検証）を実行し、ビット破損がないか検査します"
            >
              {steVerifying && <span className="ds-spinner" />}
              <span>{steVerifying ? 'MD5検証中...' : 'FLAC検証 (MD5)'}</span>
            </button>
            {optReplayGain && (
              <button
                className="ds-btn ds-btn-subtle text-xs gap-1.5"
                disabled={visibleSteRows.length === 0 || steApplyingRg}
                onClick={handleApplySteReplayGain}
                title="metaflac --add-replay-gain で音声PCMを改変せずに音量均一化タグのみ付与します"
              >
                {steApplyingRg && <span className="ds-spinner" />}
                <span>{steApplyingRg ? 'RG計算中...' : 'ReplayGain付与'}</span>
              </button>
            )}
            {activeSteRow && (
              <span
                className="h-[29px] px-2 rounded-md border inline-flex items-center gap-1.5 text-[11px] ds-mono shrink-0"
                style={{
                  background: 'var(--tray-inset)',
                  borderColor: 'var(--hairline)',
                  color: 'var(--laser)',
                }}
                title={`選択中の実ファイルのタグ形式: ${activeSteRow.tagFormat} (${activeTagMeta.summary})`}
              >
                <span style={{ color: 'var(--ink-tertiary)' }}>タグ:</span>
                <span>{activeSteRow.tagFormat}</span>
              </span>
            )}
            {hasSteMp3 && (
              <select
                className="ds-select ds-mono text-xs h-[29px]"
                value={steId3Version}
                onChange={(e) => setSteId3Version(e.target.value as 'id3v23' | 'id3v24' | 'keep')}
                title="MP3/WAV 保存時の ID3 タグバージョン（推奨: ID3v2.3）"
              >
                <option value="id3v23">MP3/WAV書込: ID3v2.3 (推奨)</option>
                <option value="id3v24">MP3/WAV書込: ID3v2.4 (UTF-8)</option>
                <option value="keep">MP3/WAV書込: 既存形式を維持</option>
              </select>
            )}
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <span
              className="text-[11.5px] ds-mono px-2 py-1 rounded"
              style={{
                background: steDirtyStats.dirtyRows > 0 ? 'var(--retry-soft)' : 'var(--accurate-soft)',
                color: steDirtyStats.dirtyRows > 0 ? 'var(--retry)' : 'var(--accurate)',
              }}
            >
              {steDirtyStats.dirtyRows > 0
                ? `未適用: ${steDirtyStats.dirtyRows}曲 (${steDirtyStats.dirtyCells}項目)`
                : '全ファイル実体と同期済 ✓'}
            </span>
            <button
              className="ds-btn ds-btn-subtle text-xs"
              disabled={steDirtyStats.dirtyRows === 0}
              onClick={() => {
                pushHistory();
                setSteTracks(steBaseline.map((b) => ({ ...b })));
                showToast('未保存の変更を破棄しました');
              }}
            >
              変更を破棄
            </button>
            <button
              className={`ds-btn ${steDirtyStats.dirtyRows > 0 || mp3NeedsId3Convert ? 'ds-btn-amber' : 'ds-btn-primary'}`}
              disabled={(steDirtyStats.dirtyRows === 0 && !mp3NeedsId3Convert) || steSaving}
              onClick={handleSaveSte}
            >
              <span>
                {steSaving
                  ? '書込中...'
                  : steDirtyStats.dirtyRows > 0
                  ? `実ファイルへ保存 (${steDirtyStats.dirtyRows}曲 · Ctrl+S)`
                  : mp3NeedsId3Convert
                  ? `ID3形式変換して保存`
                  : '実ファイルへ保存 (Ctrl+S)'}
              </span>
            </button>
          </div>
        </div>
      )}

      {/* =========================================================
          3. MAIN WORKSPACE: LEFT INSPECTOR + EXCEL SPREADSHEET
          ========================================================= */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        {/* LEFT INSPECTOR (288px) */}
        <aside
          className="w-[288px] shrink-0 border-r overflow-y-auto p-3 flex flex-col gap-2.5"
          style={{ background: 'var(--chassis)', borderColor: 'var(--hairline)' }}
        >
          {/* Cover Art */}
          <div className="flex flex-col gap-1.5">
            <div
              className="ds-cover-frame aspect-square w-full max-w-[196px] mx-auto cursor-pointer group flex items-center justify-center"
              style={{ background: 'var(--tray-inset)' }}
              onClick={() => coverInputRef.current?.click()}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                const file = e.dataTransfer.files[0];
                if (file && file.type.startsWith('image/')) applyCoverBlob(file, 'ドロップ画像');
              }}
              title="クリック・ドロップ・Ctrl+V でジャケット変更"
            >
              {activeCoverUrl ? (
                <img src={activeCoverUrl} alt="Album Cover" className="w-full h-full object-cover block" />
              ) : mode === 'cd' && (coverFetching || cdLoading) ? (
                <div className="flex flex-col items-center justify-center gap-2 text-center px-3" style={{ color: 'var(--laser)' }}>
                  <span className="ds-spinner ds-spinner-lg" />
                  <div className="text-xs font-medium">
                    {cdPhase === 'detecting_drives'
                      ? 'ドライブ確認中...'
                      : cdPhase === 'reading_toc'
                      ? 'TOC読込中...'
                      : cdPhase === 'looking_up_cddb'
                      ? 'CDDB照合中...'
                      : 'ジャケット取得中...'}
                  </div>
                </div>
              ) : (
                <div className="text-center px-3" style={{ color: 'var(--ink-muted)' }}>
                  <div className="text-xs font-medium">No Artwork</div>
                  <div className="text-[10.5px] mt-1">ドロップ / Ctrl+V</div>
                </div>
              )}
              <div
                className="absolute inset-0 flex flex-col items-center justify-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity duration-150"
                style={{ background: 'rgba(12, 14, 18, 0.74)', color: '#fff' }}
              >
                <span className="text-xs font-medium">画像ドロップ / 選択</span>
                <span className="text-[10.5px] opacity-80">最大 {optCoverMaxDim || '原寸'}px 自動最適化</span>
              </div>
              <input
                ref={coverInputRef}
                type="file"
                accept="image/*"
                className="hidden"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) applyCoverBlob(f, 'ローカル画像');
                }}
              />
            </div>

            <div className="text-[10.5px] ds-mono text-center truncate px-1" style={{ color: 'var(--ink-tertiary)' }} title={activeCoverMeta}>
              {activeCoverMeta}
            </div>
            <div className="grid grid-cols-3 gap-1">
              <button
                className="ds-btn ds-btn-subtle h-[26px] px-1 text-[11px]"
                onClick={() => openCoverSearch('web')}
                title="Web画像検索の結果をアプリ内で一覧表示し、クリック1つでジャケットに取り込みます"
              >
                Web画像検索
              </button>
              <button
                className="ds-btn ds-btn-subtle h-[26px] px-1 text-[11px]"
                onClick={() => openCoverSearch('db')}
                title="Cover Art Archive / iTunes / Deezer の公式ジャケット候補から選択します"
              >
                DB候補
              </button>
              <button
                className="ds-btn ds-btn-subtle h-[26px] px-1 text-[11px]"
                onClick={() => coverInputRef.current?.click()}
                title="ローカル画像ファイルを選択"
              >
                画像選択
              </button>
            </div>
          </div>

          {/* Album Fields */}
          <div className="flex-1 flex flex-col gap-2 min-w-0">
            <div>
              <div className="flex items-center justify-between mb-0.5">
                <label className="text-[11px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>アルバム名</label>
                <span className="text-[10px] ds-mono" style={{ color: 'var(--ink-muted)' }}>
                  {mode === 'cd' ? 'CD全体' : '選択フォルダ'}
                </span>
              </div>
              <input
                type="text"
                className="ds-input font-medium"
                value={inspectorAlbum.album}
                onChange={(e) => updateInspectorField('album', e.target.value)}
              />
            </div>

            <div>
              <div className="flex items-center justify-between mb-0.5">
                <label className="text-[11px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>アルバムアーティスト</label>
                <button
                  className="text-[11px] hover:underline cursor-pointer"
                  style={{ color: 'var(--laser)' }}
                  onClick={() => {
                    updateCells((row) => {
                      row.artist = inspectorAlbum.albumArtist;
                    });
                    showToast('表示中トラックのアーティストを統一しました');
                  }}
                >
                  全曲へ反映
                </button>
              </div>
              <input
                type="text"
                className="ds-input"
                value={inspectorAlbum.albumArtist}
                onChange={(e) => updateInspectorField('albumArtist', e.target.value)}
              />
            </div>

            {/* Sort Tags */}
            <div className="p-2 rounded-md border space-y-1.5" style={{ background: 'var(--deck)', borderColor: 'var(--hairline)' }}>
              <div className="flex items-center justify-between gap-1">
                <span className="text-[10.5px] font-semibold" style={{ color: 'var(--ink-secondary)' }}>
                  Sortタグ（{optSortScript === 'katakana' ? 'カタカナ' : 'ひらがな'}）
                </span>
                <button
                  className="text-[10.5px] hover:underline cursor-pointer inline-flex items-center gap-1 disabled:opacity-50"
                  style={{ color: 'var(--laser)' }}
                  disabled={sortGenerating}
                  onClick={handleAutoSort}
                  title="Windows標準 MS-IME と Wikipedia 日本語版からアーティスト・アルバム・全曲の読み(Sortタグ)を自動生成します"
                >
                  {sortGenerating && <span className="ds-spinner" style={{ width: 10, height: 10 }} />}
                  <span>{sortGenerating ? '読み生成中...' : '読み自動生成'}</span>
                </button>
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                <div>
                  <label className="block text-[10px] mb-0.5 ds-mono" style={{ color: 'var(--ink-tertiary)' }}>ARTISTSORT</label>
                  <input
                    type="text"
                    className="ds-input h-[26px] text-[11.5px]"
                    value={inspectorAlbum.artistSort}
                    onChange={(e) => updateInspectorField('artistSort', e.target.value)}
                  />
                </div>
                <div>
                  <label className="block text-[10px] mb-0.5 ds-mono" style={{ color: 'var(--ink-tertiary)' }}>ALBUMSORT</label>
                  <input
                    type="text"
                    className="ds-input h-[26px] text-[11.5px]"
                    value={inspectorAlbum.albumSort}
                    onChange={(e) => updateInspectorField('albumSort', e.target.value)}
                  />
                </div>
              </div>
            </div>

            <div className="grid grid-cols-2 gap-2">
              <div>
                <label className="block text-[11px] font-medium mb-0.5" style={{ color: 'var(--ink-tertiary)' }}>発売年</label>
                <input
                  type="text"
                  className="ds-input ds-mono"
                  maxLength={4}
                  value={inspectorAlbum.year}
                  onChange={(e) => updateInspectorField('year', e.target.value)}
                />
              </div>
              <div>
                <label className="block text-[11px] font-medium mb-0.5" style={{ color: 'var(--ink-tertiary)' }}>ジャンル</label>
                <input
                  type="text"
                  className="ds-input"
                  value={inspectorAlbum.genre}
                  onChange={(e) => updateInspectorField('genre', e.target.value)}
                />
              </div>
            </div>

            <div className="grid grid-cols-3 gap-2">
              <div>
                <div className="flex items-center justify-between mb-0.5">
                  <label className="text-[11px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>Disc</label>
                  {mode === 'cd' && cdTracks.length > 0 && (
                    <button
                      className="text-[10px] hover:underline cursor-pointer"
                      style={{ color: 'var(--laser)' }}
                      onClick={handleArmNextDisc}
                      title="現在のアルバム名・アーティスト・ジャケットを引き継いで次のDisc (例: Disc 2/2) の取り込み準備＆トレイ排出を行います"
                    >
                      次Discへ
                    </button>
                  )}
                </div>
                <input
                  type="text"
                  className="ds-input ds-mono text-center"
                  value={inspectorAlbum.disc}
                  onChange={(e) => updateInspectorField('disc', e.target.value)}
                />
              </div>
              <div className="col-span-2">
                <label className="block text-[11px] font-medium mb-0.5" style={{ color: 'var(--ink-tertiary)' }}>規格品番</label>
                <input
                  type="text"
                  className="ds-input ds-mono"
                  value={inspectorAlbum.catalog}
                  onChange={(e) => updateInspectorField('catalog', e.target.value)}
                />
              </div>
            </div>

            {mode === 'cd' && pendingMultiDisc && (
              <div
                className="p-2 rounded-md border flex items-center justify-between gap-2 text-[11px]"
                style={{ background: 'var(--laser-soft)', borderColor: 'var(--laser)', color: 'var(--laser)' }}
              >
                <div className="min-w-0">
                  <div className="font-semibold ds-mono">
                    Disc {pendingMultiDisc.nextDisc}/{pendingMultiDisc.totalDiscs} 引継ぎ待機中
                  </div>
                  <div className="text-[10.5px] truncate" style={{ color: 'var(--ink-secondary)' }}>
                    次のCDを挿入すると「{pendingMultiDisc.album}」を引き継ぎます
                  </div>
                </div>
                <button
                  className="ds-btn px-1.5 h-6 text-[10.5px] shrink-0"
                  onClick={() => setPendingMultiDisc(null)}
                  title="引継ぎ待機を解除"
                >
                  解除
                </button>
              </div>
            )}

            {/* Live Output Spec / Real File Detail + Tag Version */}
            <div className="mt-0.5 p-2 rounded-md border space-y-1.5" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11px] font-medium whitespace-nowrap" style={{ color: 'var(--ink-tertiary)' }}>
                  {mode === 'cd' ? '出力仕様・タグ形式' : '実ファイル詳細・タグ形式'}
                </span>
                <span
                  className="text-[10.5px] ds-mono px-1.5 py-0.5 rounded truncate"
                  style={{ background: 'var(--laser-soft)', color: 'var(--laser)' }}
                  title={activeTagMeta.summary}
                >
                  {mode === 'cd' ? activeTagMeta.shortLabel : activeSteRow?.tagFormat || '—'}
                </span>
              </div>
              <div className="text-[10.5px] ds-mono leading-snug" style={{ color: 'var(--accurate)' }}>
                {mode === 'cd'
                  ? `${cdAudioSpecText}${optWriteCue ? ' · CUE付' : ''}${optReplayGain ? ' · RG付' : ''}`
                  : activeSteRow?.spec || 'ファイル未選択'}
              </div>
              <div className="text-[10.5px] ds-mono break-all leading-relaxed pt-1 border-t" style={{ borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}>
                {pathPreviewText}
              </div>
            </div>
          </div>
        </aside>

        {/* RIGHT: EXCEL SPREADSHEET WORKBENCH */}
        <main className="flex-1 flex flex-col min-w-0 min-h-0" style={{ background: 'var(--deck)' }}>
          {/* Excel Utility Toolbar */}
          <div
            className="shrink-0 flex flex-wrap items-center justify-between gap-1.5 px-2.5 py-1.5 border-b relative"
            style={{ background: 'var(--deck-elevated)', borderColor: 'var(--hairline)' }}
          >
            <div className="flex flex-wrap items-center gap-1">
              <button className="ds-btn px-2" disabled={undoStack.length === 0} onClick={doUndo} title="元に戻す (Ctrl+Z)">↶</button>
              <button className="ds-btn px-2" disabled={redoStack.length === 0} onClick={doRedo} title="やり直す (Ctrl+Y)">↷</button>
              <div className="h-4 w-px mx-0.5" style={{ background: 'var(--hairline)' }} />
              <div className="relative">
                <button
                  className="ds-btn gap-1"
                  disabled={visibleRows.length === 0}
                  onClick={() => setCleanMenuOpen((v) => !v)}
                  title="全角→半角・feat.表記統一・波ダッシュ・Instrumental括弧・英語Title Caseを一括整形"
                >
                  <span className="ds-mono text-[11px] px-1 rounded" style={{ background: 'var(--laser-soft)', color: 'var(--laser)' }}>Ａ→A</span>
                  <span>文字整形 ▾</span>
                </button>
                {cleanMenuOpen && (
                  <>
                    <div className="fixed inset-0 z-20" onClick={() => setCleanMenuOpen(false)} />
                    <div
                      className="absolute left-0 top-full mt-1 w-64 rounded-lg border p-1.5 z-30 space-y-0.5"
                      style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}
                    >
                      {[
                        { key: 'all' as const, title: 'おまかせ一括クリーニング', desc: '全角半角・feat.・〜・括弧を一発統一' },
                        { key: 'halfwidth' as const, title: '全角英数・スペース → 半角', desc: 'Ａ→A、全角記号・スペースを半角化' },
                        { key: 'feat' as const, title: 'feat. / ft. / Feat. → feat. 統一', desc: 'フィーチャリング表記ゆれを統一' },
                        { key: 'wave' as const, title: '波ダッシュ(～/~) → 〜 ・余白整理', desc: '重複スペースと前後空白も除去' },
                        { key: 'inst' as const, title: 'Instrumental / Off Vocal 括弧統一', desc: '-Instrumental- 等を (Instrumental) へ' },
                        { key: 'titlecase' as const, title: '英語 Title Case 整形', desc: '英単語の先頭を大文字化（日本語は維持）' },
                      ].map((item) => (
                        <button
                          key={item.key}
                          className="w-full text-left px-2 py-1.5 rounded hover:bg-[var(--cell-hover)] cursor-pointer transition-colors"
                          onClick={() => handleCleanText(item.key)}
                        >
                          <div className="text-[12px] font-medium" style={{ color: item.key === 'all' ? 'var(--laser)' : 'var(--ink-primary)' }}>
                            {item.title}
                          </div>
                          <div className="text-[10.5px]" style={{ color: 'var(--ink-tertiary)' }}>
                            {item.desc}
                          </div>
                        </button>
                      ))}
                    </div>
                  </>
                )}
              </div>
              <button className="ds-btn" onClick={handleRenumber} disabled={visibleRows.length === 0}>
                <span className="ds-mono text-[11px]" style={{ color: 'var(--ink-tertiary)' }}>01..</span>
                <span>連番</span>
              </button>
              <button className="ds-btn" onClick={() => setReplaceOpen((v) => !v)} disabled={visibleRows.length === 0}>
                <span>一括置換</span>
              </button>
              <button
                className="ds-btn gap-1.5"
                onClick={handleFetchLyrics}
                disabled={visibleRows.length === 0 || lyricsFetching}
                title={`LRCLIB から全曲の歌詞を一括取得します（現在: ${optLyricsSynced ? '同期歌詞 .lrc 優先' : '通常歌詞優先'} · 設定で変更可）`}
              >
                {lyricsFetching && <span className="ds-spinner" />}
                <span>{lyricsFetching ? '歌詞検索中...' : '歌詞取得'}</span>
              </button>
            </div>

            <div className="flex items-center gap-2 text-xs">
              <span className="hidden xl:inline text-[11px] ds-mono" style={{ color: 'var(--ink-muted)' }}>
                Ctrl+Enter: 選択範囲一括 · Ctrl+D/R: コピー · Ctrl+V: 全セル貼付
              </span>
              <div className="relative">
                <button
                  className="ds-btn ds-btn-subtle text-xs gap-1"
                  onClick={() => setColMenuOpen((v) => !v)}
                  title="表示するタグ列と、現在のタグバージョンとの互換性（◎標準 / △拡張 / ✕非対応）を確認・カスタマイズ"
                >
                  <span>表示列 ({editableCols.length}) ▾</span>
                </button>
                {colMenuOpen && (
                  <>
                    <div className="fixed inset-0 z-20" onClick={() => setColMenuOpen(false)} />
                    <div
                      className="absolute right-0 top-full mt-1 w-[340px] rounded-lg border p-3 z-30 space-y-2.5"
                      style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[11.5px] font-semibold">表示するタグ項目と互換性</span>
                        <div className="flex items-center gap-2">
                          <button
                            className="text-[11px] hover:underline cursor-pointer"
                            style={{ color: 'var(--laser)' }}
                            onClick={() => setVisibleCols(DEFAULT_VISIBLE_COLS)}
                            title="ID3v2.3標準フレーム(◎)とSort・編曲をすべて表示します"
                          >
                            ID3v2.3標準
                          </button>
                          <button
                            className="text-[11px] hover:underline cursor-pointer"
                            style={{ color: 'var(--ink-secondary)' }}
                            onClick={() => setVisibleCols(COMPACT_VISIBLE_COLS)}
                            title="基本項目のみのコンパクト表示に切り替えます"
                          >
                            基本のみ
                          </button>
                        </div>
                      </div>
                      <div
                        className="px-2 py-1.5 rounded border text-[11px] flex items-center justify-between gap-2"
                        style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                        title={activeTagMeta.summary}
                      >
                        <span style={{ color: 'var(--ink-tertiary)' }}>対象タグ形式:</span>
                        <span className="ds-mono font-semibold truncate" style={{ color: 'var(--laser)' }}>
                          {activeTagMeta.label}
                        </span>
                      </div>
                      {(['basic', 'album', 'detail'] as const).map((grp) => {
                        const defs = OPTIONAL_COL_DEFS.filter((d) => d.group === grp && (!d.steOnly || mode === 'ste'));
                        if (defs.length === 0) return null;
                        const grpTitle = grp === 'basic' ? '基本・ファイル' : grp === 'album' ? 'アルバム系（行別編集）' : '詳細タグ（STE拡張）';
                        return (
                          <div key={grp} className="space-y-1">
                            <div className="text-[10.5px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>{grpTitle}</div>
                            <div className="grid grid-cols-2 gap-1">
                              {defs.map((d) => {
                                const compat = getFieldCompat(d.key, activeTagFamily);
                                const badgeColor =
                                  compat?.level === 'native'
                                    ? 'var(--accurate)'
                                    : compat?.level === 'extended'
                                    ? 'var(--retry)'
                                    : 'var(--fault)';
                                return (
                                  <label
                                    key={d.key}
                                    className="inline-flex items-center justify-between gap-1 text-[11.5px] cursor-pointer px-1.5 py-0.5 rounded hover:bg-[var(--cell-hover)]"
                                    style={{ color: 'var(--ink-secondary)' }}
                                    title={
                                      compat
                                        ? `${d.label} [${compat.symbol} ${compat.shortLabel}]\n格納先: ${compat.frame}\n${compat.note}`
                                        : d.label
                                    }
                                  >
                                    <span className="inline-flex items-center gap-1.5 min-w-0">
                                      <input
                                        type="checkbox"
                                        checked={visibleCols[d.key]}
                                        onChange={(e) => setVisibleCols((prev) => ({ ...prev, [d.key]: e.target.checked }))}
                                        className="accent-[var(--laser)] shrink-0"
                                      />
                                      <span className="truncate">{d.label}</span>
                                    </span>
                                    {compat && (
                                      <span
                                        className="text-[10px] ds-mono shrink-0 font-semibold"
                                        style={{ color: badgeColor }}
                                      >
                                        {compat.symbol}
                                      </span>
                                    )}
                                  </label>
                                );
                              })}
                            </div>
                          </div>
                        );
                      })}
                      <div
                        className="pt-2 border-t flex items-center justify-between text-[10px] ds-mono"
                        style={{ borderColor: 'var(--hairline)', color: 'var(--ink-tertiary)' }}
                      >
                        <span><span style={{ color: 'var(--accurate)' }}>◎</span> 標準フレーム</span>
                        <span><span style={{ color: 'var(--retry)' }}>△</span> 拡張(TXXX等)</span>
                        <span><span style={{ color: 'var(--fault)' }}>✕</span> 非対応/制限</span>
                      </div>
                    </div>
                  </>
                )}
              </div>
            </div>
          </div>

          {/* Formula Bar */}
          <div className="h-9 shrink-0 flex items-center gap-2 px-2.5 border-b" style={{ background: 'var(--deck)', borderColor: 'var(--hairline)' }}>
            <div
              className="w-16 h-6 flex items-center justify-center rounded text-[11.5px] ds-mono font-semibold shrink-0 border"
              style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}
            >
              {formulaAddr}
            </div>
            <span className="text-xs italic font-serif px-0.5 select-none shrink-0" style={{ color: 'var(--ink-tertiary)' }}>fx</span>
            <input
              type="text"
              className="flex-1 h-7 px-2 text-[13px] rounded border-0 outline-none"
              style={{ background: 'var(--tray-inset)', color: 'var(--ink-primary)' }}
              placeholder="セル編集（Ctrl+Enterで選択範囲へ一括適用 · Ctrl+Vで選択範囲全貼付 · Ctrl+D/R）"
              value={formulaValue}
              disabled={!activeRow || !activeCol || Boolean(activeCol?.readOnly) || ripping}
              onChange={(e) => {
                const v = e.target.value;
                if (editing) {
                  setEditing({ ...editing, value: v });
                } else if (activeCol && !activeCol.readOnly) {
                  updateCells((row, rIdx) => {
                    if (rIdx < bounds.r1 || rIdx > bounds.r2) return;
                    for (let c = bounds.c1; c <= bounds.c2; c++) {
                      const col = editableCols[c];
                      if (!col || col.readOnly) continue;
                      (row as unknown as Record<string, unknown>)[col.key] = v;
                    }
                  });
                }
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  const applyAll = e.ctrlKey || e.metaKey;
                  if (editing) {
                    commitCellEdit(editing.value, applyAll ? 0 : 1, 0, applyAll);
                  } else if (applyAll && activeCol && !activeCol.readOnly) {
                    let applied = 0;
                    updateCells((row, rIdx) => {
                      if (rIdx < bounds.r1 || rIdx > bounds.r2) return;
                      for (let c = bounds.c1; c <= bounds.c2; c++) {
                        const col = editableCols[c];
                        if (!col || col.readOnly) continue;
                        (row as unknown as Record<string, unknown>)[col.key] = formulaValue;
                        applied++;
                      }
                    });
                    if (applied > 1) showToast(`選択中の ${applied} セルへ一括適用しました（Ctrl+Enter）`, 'accurate');
                    gridWrapRef.current?.focus({ preventScroll: true });
                  } else {
                    gridWrapRef.current?.focus({ preventScroll: true });
                  }
                }
              }}
            />
          </div>

          {/* Search & Replace Bar */}
          {replaceOpen && (
            <div className="shrink-0 flex flex-wrap items-center gap-2 px-3 py-2 border-b" style={{ background: 'var(--mica-bar)', borderColor: 'var(--hairline)' }}>
              <input className="ds-input w-44" placeholder="検索文字列..." value={findText} onChange={(e) => setFindText(e.target.value)} />
              <span className="text-xs" style={{ color: 'var(--ink-tertiary)' }}>→</span>
              <input className="ds-input w-44" placeholder="置換後..." value={replaceText} onChange={(e) => setReplaceText(e.target.value)} />
              <select className="ds-select" value={replaceScope} onChange={(e) => setReplaceScope(e.target.value as 'all' | ColKey)}>
                <option value="all">表示中の全列</option>
                {editableCols.filter((c) => !c.readOnly && c.key !== 'num').map((c) => (
                  <option key={c.key} value={c.key}>{c.label}列</option>
                ))}
              </select>
              <button className="ds-btn ds-btn-subtle" onClick={handleDoReplace}>すべて置換</button>
              <button className="ds-btn ml-auto px-2" onClick={() => setReplaceOpen(false)}>✕</button>
            </div>
          )}

          {/* CD Fetch Progress & Status Banners */}
          {mode === 'cd' && (cdLoading || coverFetching) && (
            <div className="ds-indeterminate shrink-0" />
          )}
          {mode === 'cd' && cdPhase === 'looking_up_cddb' && (
            <div
              className="shrink-0 flex items-center justify-between gap-2 px-3 py-1.5 border-b text-[12px]"
              style={{ background: 'var(--laser-soft)', borderColor: 'var(--hairline)', color: 'var(--laser)' }}
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="ds-spinner shrink-0" />
                <span className="truncate font-medium">
                  MusicBrainz・freedb日本語・GnuDB から曲名とジャケットを照合中...
                </span>
              </div>
              <span className="text-[11px] ds-mono shrink-0 opacity-80">自動取得</span>
            </div>
          )}
          {mode === 'cd' && cdPhase === 'not_found' && (
            <div
              className="shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 border-b text-[12px]"
              style={{ background: 'var(--retry-soft)', borderColor: 'var(--hairline)', color: 'var(--retry)' }}
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="w-1.5 h-1.5 rounded-full shrink-0" style={{ background: 'var(--retry)' }} />
                <span className="truncate font-medium">
                  このCDはCDDBに未登録でした（トラック名を手入力するか、規格品番 / iTunes で検索できます）
                </span>
              </div>
              <button
                className="ds-btn ds-btn-subtle text-xs h-6 shrink-0"
                onClick={() => {
                  setManualQuery(cdAlbum.catalog || cdAlbum.album);
                  setSearchModalOpen(true);
                }}
              >
                規格品番 / iTunes で検索
              </button>
            </div>
          )}
          {mode === 'cd' && cdPhase === 'error' && statusMsg && (
            <div
              className="shrink-0 flex items-center justify-between gap-2 px-3 py-1.5 border-b text-[12px]"
              style={{ background: 'var(--fault-soft)', borderColor: 'var(--hairline)', color: 'var(--fault)' }}
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="w-1.5 h-1.5 rounded-full shrink-0" style={{ background: 'var(--fault)' }} />
                <span className="truncate font-medium">{statusMsg}</span>
              </div>
              {selectedDrive && (
                <button
                  className="ds-btn ds-btn-subtle text-[11px] h-6 px-2 shrink-0"
                  onClick={() => openDiscInspector()}
                >
                  ディスク素性を調べる
                </button>
              )}
            </div>
          )}
          {mode === 'cd' && nonAudioMedia && (
            <div
              className="shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 border-b text-[12px]"
              style={{ background: 'var(--retry-soft)', borderColor: 'var(--hairline)', color: 'var(--retry)' }}
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="w-2 h-2 rounded-full shrink-0" style={{ background: 'var(--retry)' }} />
                <span className="truncate font-medium">
                  {nonAudioMedia.label}
                  {nonAudioMedia.volumeLabel ? `『${nonAudioMedia.volumeLabel}』` : ''}
                  {nonAudioMedia.profile ? ` [${nonAudioMedia.profile}]` : ''}
                  {' — '}
                  {nonAudioMedia.explanation || '音楽CD（CD-DA）ではないため取り込み対象外です'}
                </span>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  className="ds-btn ds-btn-subtle text-[11px] h-6 px-2"
                  onClick={() => openDiscInspector()}
                >
                  ディスク素性を見る
                </button>
                {selectedDrive && (
                  <button
                    className="ds-btn ds-btn-subtle text-[11px] h-6 px-2"
                    onClick={async () => {
                      try {
                        await ejectOpticalDrive(selectedDrive);
                        setNonAudioMedia(null);
                        lastNonAudioMediaKeyRef.current = '';
                        showToast(`${selectedDrive}\\ トレイを排出しました`);
                      } catch (e) {
                        showToast(String(e), 'fault');
                      }
                    }}
                  >
                    イジェクト
                  </button>
                )}
              </div>
            </div>
          )}
          {mode === 'cd' && cdEjectedWithResults && cdTracks.length > 0 && (
            <div
              className="shrink-0 flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 border-b text-[12px]"
              style={{ background: 'var(--accurate-soft)', borderColor: 'var(--hairline)', color: 'var(--accurate)' }}
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="w-2 h-2 rounded-full shrink-0" style={{ background: 'var(--accurate)' }} />
                <span className="truncate font-medium">
                  取込完了済みの結果を表示中（CD排出済 · 履歴に自動保存済）— 次のCDを挿入すると自動で切り替わります
                </span>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                {lastOutputDir && (
                  <button
                    className="ds-btn ds-btn-subtle text-[11px] h-6 px-2"
                    onClick={() => openFolderInExplorer(lastOutputDir)}
                  >
                    出力先を開く
                  </button>
                )}
                {lastOutputDir && (
                  <button
                    className="ds-btn ds-btn-subtle text-[11px] h-6 px-2"
                    onClick={() => openPathsInSte([lastOutputDir])}
                    title="取り込んだフォルダをタグ編集 (STE) モードで開きます"
                  >
                    STEでタグ編集
                  </button>
                )}
                <button
                  className="ds-btn ds-btn-subtle text-[11px] h-6 px-2"
                  onClick={() => {
                    if (ripHistory.length > 0) setSelectedHistoryId(ripHistory[0].id);
                    setLogModalOpen(true);
                  }}
                >
                  履歴・ログ
                </button>
                <button
                  className="ds-btn ds-btn-subtle text-[11px] h-6 px-2"
                  onClick={handleClearEjectedResults}
                  title="結果表示をクリアしてCD待機画面に戻します（履歴には残ります）"
                >
                  クリア
                </button>
              </div>
            </div>
          )}

          {/* Spreadsheet Grid */}
          <div
            ref={gridWrapRef}
            className="ds-grid-wrap flex-1 min-h-0"
            tabIndex={0}
            onKeyDown={handleGridKeyDown}
          >
            {visibleRows.length === 0 ? (
              <div className="h-full flex flex-col items-center justify-center gap-3 p-8 text-center">
                {mode === 'cd' && (cdPhase === 'detecting_drives' || cdPhase === 'reading_toc') ? (
                  <>
                    <span className="ds-spinner ds-spinner-lg" />
                    <div className="text-[15px] font-semibold" style={{ color: 'var(--ink-primary)' }}>
                      {cdPhase === 'detecting_drives'
                        ? '光学ドライブを確認しています...'
                        : 'CDのTOCを読み込んでいます...'}
                    </div>
                    <p className="text-[12.5px] max-w-md m-0 leading-relaxed" style={{ color: 'var(--ink-secondary)' }}>
                      音楽CDを検出すると、MusicBrainz・freedb日本語・GnuDB から自動で曲名とジャケットを取得します。
                    </p>
                  </>
                ) : (
                  <>
                    <div className="text-[15px] font-semibold" style={{ color: 'var(--ink-primary)' }}>
                      {mode === 'cd' ? '音楽CDが読み込まれていません' : 'フォルダが選択されていません'}
                    </div>
                    <p className="text-[12.5px] max-w-md m-0 leading-relaxed" style={{ color: 'var(--ink-secondary)' }}>
                      {mode === 'cd'
                        ? '光学ドライブに音楽CDを挿入して「再読込」を押すと、MusicBrainz・freedb日本語・GnuDBから自動で曲名とジャケットを取得します。'
                        : '「フォルダを開く」から既存のFLAC・MP3・M4Aフォルダを選ぶと、Excel感覚でタグとファイル名を一括編集できます。'}
                    </p>
                    <div className="flex items-center gap-2 mt-1">
                      {mode === 'cd' ? (
                        <>
                          <button className="ds-btn ds-btn-primary" onClick={() => (selectedDrive ? scanDrive(selectedDrive) : refreshEnvironment())}>
                            ドライブを再スキャン
                          </button>
                          <button className="ds-btn ds-btn-subtle h-[33px]" onClick={() => setMode('ste')}>
                            フォルダタグ編集モードへ
                          </button>
                        </>
                      ) : (
                        <button className="ds-btn ds-btn-primary" onClick={handleOpenSteFolder}>
                          音楽フォルダを開く...
                        </button>
                      )}
                    </div>
                  </>
                )}
              </div>
            ) : (
              <table className="ds-table">
                <thead>
                  <tr>
                    <th style={{ width: '34px', textAlign: 'center', padding: 0 }}>
                      <input
                        type="checkbox"
                        className="accent-[var(--laser)] cursor-pointer align-middle"
                        checked={visibleRows.every((r) => ('checked' in r ? r.checked !== false : true))}
                        onChange={(e) => {
                          const v = e.target.checked;
                          updateCells((row) => {
                            row.checked = v;
                          }, false);
                        }}
                      />
                    </th>
                    <th style={{ width: '34px', textAlign: 'center', padding: 0 }} title="試聴（取り込み前はCD直接再生・取り込み後はFLAC再生）">▶</th>
                    {editableCols.map((col) => {
                      const compat = getFieldCompat(col.key, activeTagFamily);
                      const warnColor = compat?.level === 'unsupported' ? 'var(--fault)' : 'var(--retry)';
                      return (
                        <th
                          key={col.key}
                          style={{ width: col.width, textAlign: col.align || 'left' }}
                          title={
                            compat
                              ? `${col.label}（${activeTagMeta.shortLabel}）: ${compat.symbol} ${compat.shortLabel}\n格納先: ${compat.frame}\n${compat.note}`
                              : col.key === 'tagFormat'
                              ? `タグ形式（${activeTagMeta.label}）`
                              : col.label
                          }
                        >
                          <span className="ds-mono mr-1" style={{ color: 'var(--ink-muted)', fontWeight: 400 }}>{col.letter}</span>
                          <span>{col.label}</span>
                          {compat && compat.level !== 'native' && (
                            <span
                              className="ds-mono ml-1 text-[10px] font-semibold"
                              style={{ color: warnColor }}
                            >
                              {compat.symbol}
                            </span>
                          )}
                        </th>
                      );
                    })}
                    <th style={{ width: '56px', textAlign: 'right' }}>時間</th>
                    <th style={{ width: mode === 'cd' ? '234px' : '168px' }}>
                      {mode === 'cd' ? 'AR / Verify（独立検証）' : '実ファイル同期 / MD5'}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {visibleRows.map((row, r) => {
                    const rowDirty = countRowDirty(row, r);
                    const isChecked = 'checked' in row ? row.checked !== false : true;
                    const justSaved = 'justSaved' in row && row.justSaved;
                    const lockedErr = 'lockedError' in row ? row.lockedError : '';
                    const isPlayingThis = playingTrack?.id === row.id && !isPaused;
                    const isLoadingPreview = previewLoadingId === row.id;
                    const hasLocalCd = !('filePath' in row) && Boolean(row.outputPath);

                    return (
                      <tr
                        key={row.id}
                        className={[
                          !isChecked ? 'row-unchecked' : '',
                          rowDirty > 0 ? 'row-dirty' : '',
                          justSaved ? 'row-just-saved' : '',
                          lockedErr ? 'row-locked' : '',
                        ].join(' ')}
                      >
                        <td style={{ textAlign: 'center' }}>
                          <input
                            type="checkbox"
                            className="accent-[var(--laser)] cursor-pointer align-middle"
                            checked={isChecked}
                            onChange={(e) => {
                              const v = e.target.checked;
                              updateCells((item, i) => {
                                if (i === r) item.checked = v;
                              }, false);
                            }}
                          />
                        </td>

                        <td style={{ textAlign: 'center' }}>
                          <button
                            className={`ds-play-btn ${isPlayingThis ? 'playing' : ''}`}
                            disabled={isLoadingPreview}
                            onClick={() => handleTogglePlay(row)}
                            title={
                              mode === 'ste'
                                ? '実ファイルを試聴'
                                : hasLocalCd
                                ? '取り込み済みローカルFLACを試聴'
                                : 'CDからリアルタイム直接再生（フル尺・シーク対応）'
                            }
                          >
                            {isLoadingPreview ? <span className="ds-spinner" style={{ width: 10, height: 10 }} /> : isPlayingThis ? '❚❚' : '▶'}
                          </button>
                        </td>

                        {editableCols.map((col, c) => {
                          const curVal = getCellVal(row, col.key);
                          const baseVal = getBaseCellVal(row, col.key, r);
                          const dirty = !col.readOnly && curVal !== baseVal;
                          const isActive = active.r === r && active.c === c;
                          const inRange = r >= bounds.r1 && r <= bounds.r2 && c >= bounds.c1 && c <= bounds.c2;
                          const isEditingThis = editing?.r === r && editing?.c === c;
                          const isFillPrev =
                            fillDrag &&
                            c === fillDrag.col &&
                            r !== fillDrag.startR &&
                            r >= Math.min(fillDrag.startR, fillDrag.endR) &&
                            r <= Math.max(fillDrag.startR, fillDrag.endR);

                          return (
                            <td
                              key={col.key}
                              className={[
                                dirty ? 'cell-dirty' : '',
                                inRange ? 'cell-in-range' : '',
                                isActive && !isEditingThis ? 'cell-active' : '',
                                isEditingThis ? 'cell-editing' : '',
                                isFillPrev ? 'cell-fill-preview' : '',
                              ].join(' ')}
                              onMouseDown={(e) => {
                                if ((e.target as HTMLElement).classList.contains('ds-fill-handle')) return;
                                if (editing && !(editing.r === r && editing.c === c)) {
                                  commitCellEdit(editing.value, 0, 0);
                                }
                                if (e.shiftKey) setActive({ r, c });
                                else {
                                  setActive({ r, c });
                                  setAnchor({ r, c });
                                  setIsSelecting(true);
                                }
                              }}
                              onMouseEnter={() => {
                                if (fillDrag) {
                                  setFillDrag((prev) => (prev ? { ...prev, endR: r } : null));
                                  return;
                                }
                                if (isSelecting) setActive({ r, c });
                              }}
                              onDoubleClick={() => {
                                if (!ripping && !col.readOnly) setEditing({ r, c, original: curVal, value: curVal });
                              }}
                            >
                              {isEditingThis ? (
                                <input
                                  autoFocus
                                  className={`ds-cell-editor ${col.mono ? 'ds-mono' : ''} ${col.align === 'center' ? 'text-center' : ''}`}
                                  value={editing.value}
                                  onChange={(e) => setEditing({ ...editing, value: e.target.value })}
                                  onKeyDown={(e) => {
                                    if (e.key === 'Enter') {
                                      e.preventDefault();
                                      const applyAll = e.ctrlKey || e.metaKey;
                                      commitCellEdit(editing.value, applyAll ? 0 : 1, 0, applyAll);
                                    } else if (e.key === 'Tab') {
                                      e.preventDefault();
                                      commitCellEdit(editing.value, 0, e.shiftKey ? -1 : 1);
                                    } else if (e.key === 'Escape') {
                                      e.preventDefault();
                                      setEditing(null);
                                    }
                                  }}
                                  onBlur={() => commitCellEdit(editing.value, 0, 0)}
                                />
                              ) : (
                                <>
                                  <div
                                    className={`ds-cell-inner ${col.mono ? 'ds-mono' : ''} ${col.align === 'center' ? 'justify-center' : ''}`}
                                    style={{
                                      color:
                                        col.key === 'num'
                                          ? 'var(--ink-tertiary)'
                                          : col.key === 'tagFormat'
                                          ? 'var(--laser)'
                                          : col.key === 'filename'
                                          ? 'var(--ink-secondary)'
                                          : undefined,
                                      fontSize: col.key === 'tagFormat' ? '11px' : undefined,
                                    }}
                                    title={dirty ? `未保存の編集\n変更前: ${baseVal || '(空)'}\n変更後: ${curVal || '(空)'}` : curVal}
                                  >
                                    <span className={`truncate block ${col.align === 'center' ? 'text-center' : 'w-full'}`}>{curVal}</span>
                                  </div>
                                  {r === bounds.r2 && c === bounds.c2 && !ripping && !col.readOnly && (
                                    <div
                                      className="ds-fill-handle"
                                      title="ドラッグまたはダブルクリックでオートフィル"
                                      onMouseDown={(e) => {
                                        e.stopPropagation();
                                        e.preventDefault();
                                        setFillDrag({ startR: r, endR: r, col: c });
                                      }}
                                      onDoubleClick={(e) => {
                                        e.stopPropagation();
                                        if (r < visibleRows.length - 1) {
                                          const seed = curVal;
                                          const isNum = col.key === 'num' && /^\d+$/.test(seed);
                                          const baseN = isNum ? parseInt(seed, 10) : 0;
                                          updateCells((item, idx) => {
                                            if (idx <= r) return;
                                            (item as unknown as Record<string, unknown>)[col.key] = isNum
                                              ? String(baseN + (idx - r)).padStart(2, '0')
                                              : seed;
                                          });
                                          showToast(`下端までオートフィル適用（${visibleRows.length - 1 - r}セル）`);
                                        }
                                      }}
                                    />
                                  )}
                                </>
                              )}
                            </td>
                          );
                        })}

                        <td>
                          <div className="ds-cell-inner ds-mono justify-end" style={{ color: 'var(--ink-tertiary)', cursor: 'default' }}>
                            {row.duration}
                          </div>
                        </td>

                        {/* Mode-specific status column (Independent AR & Verify badges / STE sync + MD5) */}
                        <td>
                          {mode === 'cd' ? (
                            (() => {
                              const tr = row as CdTrackRow;
                              if (tr.status === 'reading' || tr.status === 'retry') {
                                return (
                                  <div className="ds-cell-inner text-[11px] ds-mono gap-2">
                                    <div className="ds-progress-track">
                                      <div className="ds-progress-fill" style={{ width: `${tr.progress}%`, background: tr.status === 'retry' ? 'var(--retry)' : 'var(--laser)' }} />
                                    </div>
                                    <span style={{ color: tr.status === 'retry' ? 'var(--retry)' : 'var(--ink-secondary)' }}>
                                      {tr.status === 'retry' ? 'C2再読' : tr.speed}
                                    </span>
                                  </div>
                                );
                              }
                              if (tr.status === 'encoding') {
                                return (
                                  <div className="ds-cell-inner text-[11px] ds-mono gap-2">
                                    <div className="ds-progress-track">
                                      <div className="ds-progress-fill" style={{ width: `${tr.progress}%`, background: 'var(--accurate)' }} />
                                    </div>
                                    <span>{activeCodec?.shortName || 'FLAC'}</span>
                                  </div>
                                );
                              }
                              if (tr.status === 'done') {
                                const arStyle =
                                  tr.arStatus === 'accurate'
                                    ? { background: 'var(--accurate-soft)', color: 'var(--accurate)' }
                                    : tr.arStatus === 'mismatch'
                                    ? { background: 'var(--retry-soft)', color: 'var(--retry)' }
                                    : { background: 'var(--hairline-soft)', color: 'var(--ink-tertiary)' };
                                const verStyle =
                                  tr.verifyStatus === 'ok'
                                    ? { background: 'var(--accurate-soft)', color: 'var(--accurate)' }
                                    : tr.verifyStatus === 'fail'
                                    ? { background: 'var(--fault-soft)', color: 'var(--fault)' }
                                    : { background: 'var(--hairline-soft)', color: 'var(--ink-tertiary)' };
                                return (
                                  <div className="ds-cell-inner text-[10.5px] ds-mono justify-between gap-1 w-full">
                                    <div className="flex items-center gap-1 min-w-0">
                                      <span
                                        className="px-1.5 py-0.5 rounded truncate"
                                        style={arStyle}
                                        title={
                                          tr.arStatus === 'mismatch'
                                            ? 'AccurateRip 不一致: 別プレス盤（初回/再発/日本盤違い）またはドライブの Read Offset 差異の可能性があります。Verify ✓ ならFLAC変換自体は破損なく完全です。'
                                            : 'AccurateRip v2: CDドライブの読込PCMが世界中のユーザー結果と1ビットも違わず一致したかの検証'
                                        }
                                      >
                                        {tr.arText || 'AR —'}
                                      </span>
                                      <span
                                        className="px-1.5 py-0.5 rounded shrink-0"
                                        style={verStyle}
                                        title="FLAC Verify (--verify): エンコードしたFLACを即デコードし元PCM＆MD5と完全一致したかの検証"
                                      >
                                        {tr.verifyText || 'Verify ✓'}
                                      </span>
                                    </div>
                                    <div className="flex items-center gap-1 shrink-0">
                                      <span style={{ color: 'var(--ink-tertiary)' }}>{tr.ratio}</span>
                                      {!ripping && (
                                        <button
                                          className="px-1 hover:underline cursor-pointer"
                                          style={{ color: 'var(--ink-secondary)', background: 'transparent', border: 'none' }}
                                          title="この曲だけ上書きで再リッピング"
                                          onClick={() => handleRipSingleTrack(tr)}
                                        >
                                          ↻
                                        </button>
                                      )}
                                    </div>
                                  </div>
                                );
                              }
                              if (tr.status === 'existing' || tr.status === 'skipped') {
                                return (
                                  <div className="ds-cell-inner text-[11px] ds-mono justify-between gap-1 w-full">
                                    <span
                                      className="px-1.5 py-0.5 rounded"
                                      style={{ background: 'var(--accurate-soft)', color: 'var(--accurate)' }}
                                      title={tr.outputPath || '出力先にファイルが存在します'}
                                    >
                                      ✓ {tr.status === 'skipped' ? 'スキップ済' : '既取得'}
                                    </span>
                                    {!ripping && (
                                      <button
                                        className="text-[11px] px-1 hover:underline cursor-pointer"
                                        style={{ color: 'var(--laser)', background: 'transparent', border: 'none' }}
                                        title="既存ファイルを上書きしてこの曲だけ取り直す"
                                        onClick={() => handleRipSingleTrack(tr)}
                                      >
                                        ↻ 再取得
                                      </button>
                                    )}
                                  </div>
                                );
                              }
                              if (tr.status === 'error') {
                                return (
                                  <div className="ds-cell-inner text-[11px] ds-mono justify-between gap-1 w-full">
                                    <span style={{ color: 'var(--fault)' }} title={tr.error || 'リッピングエラー'}>
                                      ✕ エラー
                                    </span>
                                    {!ripping && (
                                      <button
                                        className="text-[11px] px-1 hover:underline cursor-pointer"
                                        style={{ color: 'var(--laser)', background: 'transparent', border: 'none' }}
                                        title="この曲だけ再試行"
                                        onClick={() => handleRipSingleTrack(tr)}
                                      >
                                        ↻ 再試行
                                      </button>
                                    )}
                                  </div>
                                );
                              }
                              if (!tr.checked) return <div className="ds-cell-inner text-[11.5px]" style={{ color: 'var(--ink-muted)' }}>対象外</div>;
                              return <div className="ds-cell-inner text-[11.5px]" style={{ color: 'var(--ink-tertiary)' }}>待機中</div>;
                            })()
                          ) : (() => {
                            const st = row as SteTrack;
                            return (
                              <div className="ds-cell-inner text-[11px] ds-mono justify-between gap-1 w-full">
                                <div className="min-w-0 truncate">
                                  {lockedErr ? (
                                    <span style={{ color: 'var(--fault)' }} title={lockedErr}>● 書込失敗</span>
                                  ) : justSaved ? (
                                    <span style={{ color: 'var(--accurate)' }}>✓ 保存済</span>
                                  ) : rowDirty > 0 ? (
                                    <span style={{ color: 'var(--retry)' }}>● 未保存 ({rowDirty})</span>
                                  ) : (
                                    <span style={{ color: 'var(--ink-muted)' }}>同期済</span>
                                  )}
                                </div>
                                <div className="flex items-center gap-1 shrink-0">
                                  {st.verifyStatus === 'ok' && (
                                    <span
                                      className="px-1 py-0.5 rounded text-[10px]"
                                      style={{ background: 'var(--accurate-soft)', color: 'var(--accurate)' }}
                                      title={st.verifyDetail}
                                    >
                                      MD5 ✓
                                    </span>
                                  )}
                                  {st.verifyStatus === 'fail' && (
                                    <span
                                      className="px-1 py-0.5 rounded text-[10px]"
                                      style={{ background: 'var(--fault-soft)', color: 'var(--fault)' }}
                                      title={st.verifyDetail}
                                    >
                                      破損 ✕
                                    </span>
                                  )}
                                  {rowDirty > 0 && (
                                    <button
                                      className="text-[11px] px-1 hover:underline cursor-pointer"
                                      style={{ color: 'var(--ink-secondary)', background: 'transparent', border: 'none' }}
                                      title="この行を実ファイルの状態へ戻す"
                                      onClick={() => {
                                        const b = steBaselineMap.get(row.id);
                                        if (!b) return;
                                        pushHistory();
                                        setSteTracks((prev) => prev.map((t) => (t.id === row.id ? { ...b } : t)));
                                        showToast('選択行を実ファイルの状態へ戻しました');
                                      }}
                                    >
                                      ↩
                                    </button>
                                  )}
                                </div>
                              </div>
                            );
                          })()}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
          </div>

          {/* Mini Real Audio Audition Player */}
          {playingTrack && (
            <div className="h-10 shrink-0 flex items-center gap-2.5 px-3 border-t" style={{ background: 'var(--deck-elevated)', borderColor: 'var(--hairline)' }}>
              <div className="flex items-center gap-1 shrink-0">
                <button
                  className="ds-btn px-1.5 h-7 text-xs"
                  onClick={() => handlePlayAdjacent(-1)}
                  title="前の曲へ"
                >
                  ⏮
                </button>
                <button
                  className="ds-play-btn playing shrink-0"
                  onClick={() => {
                    const a = audioRef.current;
                    if (!a) return;
                    if (a.paused) { a.play().catch(() => {}); setIsPaused(false); }
                    else { a.pause(); setIsPaused(true); }
                  }}
                  title={isPaused ? '再生' : '一時停止'}
                >
                  {isPaused ? '▶' : '❚❚'}
                </button>
                <button
                  className="ds-btn px-1.5 h-7 text-xs"
                  onClick={() => handlePlayAdjacent(1)}
                  title="次の曲へ"
                >
                  ⏭
                </button>
              </div>
              <span
                className="text-[10.5px] ds-mono px-1.5 py-0.5 rounded shrink-0"
                style={{
                  background: playingTrack.source === 'cd' ? 'var(--laser-soft)' : 'var(--accurate-soft)',
                  color: playingTrack.source === 'cd' ? 'var(--laser)' : 'var(--accurate)',
                }}
              >
                {playingTrack.sourceLabel}
              </span>
              <div className="min-w-0 w-44 shrink-0">
                <div className="text-[12px] font-medium truncate">{playingTrack.title}</div>
                <div className="text-[10.5px] truncate" style={{ color: 'var(--ink-tertiary)' }}>{playingTrack.artist}</div>
              </div>
              <span className="text-[11px] ds-mono shrink-0" style={{ color: 'var(--ink-tertiary)' }}>{formatDuration(playCur)}</span>
              <input
                type="range"
                min={0}
                max={Math.max(1, playDur)}
                value={Math.min(playCur, Math.max(1, playDur))}
                className="flex-1 accent-[var(--laser)] cursor-pointer h-1"
                onChange={(e) => {
                  const v = Number(e.target.value);
                  if (audioRef.current) audioRef.current.currentTime = v;
                  setPlayCur(v);
                }}
              />
              <span className="text-[11px] ds-mono shrink-0" style={{ color: 'var(--ink-tertiary)' }}>{formatDuration(playDur)}</span>
              <button
                className="ds-btn px-2 h-6 text-[10.5px] ds-mono shrink-0"
                style={{
                  background: playAutoNext ? 'var(--laser-soft)' : 'transparent',
                  color: playAutoNext ? 'var(--laser)' : 'var(--ink-tertiary)',
                }}
                onClick={() => setPlayAutoNext((v) => !v)}
                title="曲の終了時に自動で次の曲へ進みます"
              >
                連続 {playAutoNext ? 'ON' : 'OFF'}
              </button>
              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={playVol}
                className="w-16 accent-[var(--laser)] cursor-pointer h-1"
                onChange={(e) => {
                  const v = Number(e.target.value);
                  setPlayVol(v);
                  if (audioRef.current) audioRef.current.volume = v;
                }}
              />
              <button
                className="ds-btn px-1.5 text-xs"
                onClick={() => {
                  audioRef.current?.pause();
                  if (audioRef.current) audioRef.current.src = '';
                  setPlayingTrack(null);
                }}
              >
                ✕
              </button>
            </div>
          )}
        </main>
      </div>

      {/* =========================================================
          4. STATUS BAR (30px)
          ========================================================= */}
      <footer
        className="h-[30px] shrink-0 flex items-center justify-between px-3 border-t text-[11.5px] select-none"
        style={{ background: 'var(--mica-bar)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}
      >
        <div className="flex items-center gap-3 min-w-0 truncate">
          {mode === 'cd' ? (
            <button
              className="inline-flex items-center gap-1.5 shrink-0 cursor-pointer hover:underline bg-transparent border-0 p-0 text-inherit"
              disabled={!activeDriveObj}
              onClick={() => activeDriveObj && setDriveModalOpen(true)}
              title="クリックで光学ドライブのハードウェア詳細（FW・キャッシュ・速度・C2・Accurate Stream・Read Offset）を表示"
            >
              <span className="w-1.5 h-1.5 rounded-full" style={{ background: 'var(--accurate)' }} />
              <span>
                {activeDriveObj
                  ? `AR v1/v2 · Offset ${
                      optReadOffsetOverride.trim() !== ''
                        ? `${Number(optReadOffsetOverride) >= 0 ? '+' : ''}${optReadOffsetOverride}手動`
                        : typeof driveOffsets[activeDriveObj.label] === 'number'
                        ? `${driveOffsets[activeDriveObj.label] >= 0 ? '+' : ''}${driveOffsets[activeDriveObj.label]}実測済`
                        : `${activeDriveObj.readOffset >= 0 ? '+' : ''}${activeDriveObj.readOffset}${activeDriveObj.offsetVerified ? 'DB' : '既定'}`
                    }${activeDriveObj.firmware ? ` · FW ${activeDriveObj.firmware}` : ''}${
                      activeDriveObj.busType ? ` · ${activeDriveObj.busType}` : ''
                    }${activeDriveObj.c2Pointers ? ' · C2' : ''}${
                      activeDriveObj.accurateStream ? ' · AS' : ''
                    }`
                  : 'AR v1/v2 待機'}
              </span>
            </button>
          ) : (
            <span className="inline-flex items-center gap-1.5 shrink-0">
              <span className="w-1.5 h-1.5 rounded-full" style={{ background: steDirtyStats.dirtyRows > 0 ? 'var(--retry)' : 'var(--accurate)' }} />
              <span>
                {steDirtyStats.dirtyRows > 0
                  ? `未保存 ${steDirtyStats.dirtyRows}ファイル`
                  : '実ファイル同期済'}
              </span>
            </span>
          )}
          <span className="hidden sm:inline" style={{ color: 'var(--hairline-strong)' }}>|</span>
          <span className="inline-flex items-center gap-1.5 min-w-0 truncate">
            {((mode === 'cd' && (cdLoading || coverFetching)) || steSaving || steVerifying || previewLoadingId !== null) && (
              <span className="ds-spinner shrink-0" />
            )}
            <span className="ds-mono truncate" style={{ color: 'var(--laser)' }}>
              {statusMsg || (activeCodec?.name ?? 'FLAC 1.5')}
            </span>
          </span>
        </div>
        <div className="flex items-center gap-3 shrink-0 ds-mono">
          <span style={{ color: 'var(--ink-tertiary)' }}>
            {visibleRows.length > 0 ? `${(bounds.r2 - bounds.r1 + 1) * (bounds.c2 - bounds.c1 + 1)}セル選択` : '0件'}
          </span>
          <span style={{ color: 'var(--hairline-strong)' }}>|</span>
          <span>{selectedRows.length}曲 · {formatDuration(totalSec)}</span>
        </div>
      </footer>

      {/* =========================================================
          SETTINGS & ENCODER PLUGINS DRAWER
          ========================================================= */}
      {settingsOpen && (
        <>
          <div className="fixed inset-0 z-30" style={{ background: 'rgba(0,0,0,0.45)' }} onClick={() => setSettingsOpen(false)} />
          <aside
            className="fixed top-0 right-0 bottom-0 w-[390px] max-w-[94vw] z-40 flex flex-col border-l"
            style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}
          >
            <div className="h-12 shrink-0 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <h2 className="text-sm font-semibold">設定・エンコーダプラグイン</h2>
              <button className="ds-btn px-2" onClick={() => setSettingsOpen(false)}>✕</button>
            </div>
            <div className="flex-1 overflow-y-auto p-4 space-y-4 text-[12.5px]">
              <section className="space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-[11.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>バージョン・自動アップデート</h3>
                  <button
                    className="text-[11px] hover:underline cursor-pointer"
                    style={{ color: 'var(--laser)' }}
                    onClick={() => openExternalUrl(`https://github.com/${updaterConfig.repo}/releases`)}
                  >
                    GitHub Releases ↗
                  </button>
                </div>
                <div
                  className="p-2.5 rounded border space-y-2"
                  style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <img src="/icon.png" alt="DiscSheet" className="w-7 h-7 rounded-[6px] shrink-0" />
                      <div className="min-w-0">
                        <div className="font-semibold text-[13px] leading-tight">
                          DiscSheet <span className="ds-mono text-[12px]" style={{ color: 'var(--laser)' }}>v{appVersion}</span>
                        </div>
                        <div className="text-[10.5px] truncate" style={{ color: 'var(--ink-tertiary)' }}>
                          {updateChecking
                            ? '最新版を確認中...'
                            : updateInfo
                            ? updateInfo.message
                            : '起動時に自動で最新版を確認します'}
                        </div>
                      </div>
                    </div>
                    <button
                      className="ds-btn ds-btn-subtle text-xs shrink-0 gap-1"
                      disabled={updateChecking || updateInstalling}
                      onClick={() => runUpdateCheck(false)}
                    >
                      {updateChecking && <span className="ds-spinner" />}
                      <span>{updateChecking ? '確認中' : '最新版を確認'}</span>
                    </button>
                  </div>

                  {updateInfo?.hasUpdate && (
                    <div className="flex items-center justify-between gap-2 pt-1.5 border-t" style={{ borderColor: 'var(--hairline)' }}>
                      <span className="text-[11.5px] font-medium ds-mono" style={{ color: 'var(--accurate)' }}>
                        v{updateInfo.latestVersion} が利用可能
                      </span>
                      <button
                        className="ds-btn ds-btn-primary h-7 text-[11.5px] px-2.5"
                        onClick={() => {
                          setSettingsOpen(false);
                          setUpdateModalOpen(true);
                        }}
                      >
                        詳細・自動アップデート
                      </button>
                    </div>
                  )}

                  <div className="pt-1.5 border-t space-y-1.5" style={{ borderColor: 'var(--hairline)' }}>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11px]" style={{ color: 'var(--ink-secondary)' }}>
                        Privateリポ用 GitHubトークン（任意）
                      </span>
                      <span
                        className="px-1.5 py-0.5 rounded text-[10px] ds-mono"
                        style={{
                          background: updaterConfig.hasToken ? 'var(--accurate-soft)' : 'var(--hairline)',
                          color: updaterConfig.hasToken ? 'var(--accurate)' : 'var(--ink-muted)',
                        }}
                      >
                        {updaterConfig.hasToken ? '設定済' : '未設定'}
                      </span>
                    </div>
                    <div className="flex gap-1.5">
                      <input
                        type="password"
                        className="ds-input ds-mono flex-1 text-[11.5px]"
                        placeholder={updaterConfig.hasToken ? '新しいトークンで上書き (ghp_ / github_pat_)' : 'github_pat_... (Contents: Read)'}
                        value={githubTokenInput}
                        onChange={(e) => setGithubTokenInput(e.target.value)}
                      />
                      <button
                        className="ds-btn ds-btn-subtle text-xs px-2.5 shrink-0"
                        disabled={!githubTokenInput.trim()}
                        onClick={() => handleSaveGithubToken(githubTokenInput)}
                      >
                        保存
                      </button>
                      {updaterConfig.hasToken && (
                        <button
                          className="ds-btn text-xs px-2 shrink-0"
                          onClick={() => handleSaveGithubToken(null)}
                          title="保存済みトークンを削除"
                        >
                          削除
                        </button>
                      )}
                    </div>
                    <p className="text-[10.5px] leading-relaxed m-0" style={{ color: 'var(--ink-muted)' }}>
                      ※ リポジトリがPrivateの間のみ読取専用PATが必要です。Public化するとトークン未設定のまま自動更新されます。
                    </p>
                  </div>
                </div>
              </section>

              <div className="h-px" style={{ background: 'var(--hairline)' }} />

              <section className="space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-[11.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>エンコーダ (encoders\)</h3>
                  <button className="text-[11px] hover:underline cursor-pointer" style={{ color: 'var(--laser)' }} onClick={() => openFolderInExplorer(encodersDir)}>
                    フォルダを開く
                  </button>
                </div>
                <div className="space-y-1.5 ds-mono text-[11.5px]">
                  {encoders.map((enc) => (
                    <div
                      key={enc.id}
                      className="p-2 rounded border flex items-center justify-between gap-2"
                      style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                    >
                      <div className="min-w-0">
                        <div className="font-semibold truncate">{enc.executable} <span className="font-normal" style={{ color: 'var(--ink-tertiary)' }}>({enc.shortName})</span></div>
                        <div className="text-[10.5px] truncate" style={{ color: 'var(--ink-tertiary)' }}>{enc.description}</div>
                      </div>
                      <span
                        className="px-1.5 py-0.5 rounded text-[10px] shrink-0"
                        style={{
                          background: enc.available ? 'var(--accurate-soft)' : 'var(--hairline)',
                          color: enc.available ? 'var(--accurate)' : 'var(--ink-muted)',
                        }}
                      >
                        {enc.available ? '有効' : '未配置'}
                      </span>
                    </div>
                  ))}
                </div>
              </section>

              <div className="h-px" style={{ background: 'var(--hairline)' }} />

              <section className="space-y-2.5">
                <h3 className="text-[11.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>リッピング・タグ形式・精度</h3>
                <div className="flex items-center justify-between gap-2">
                  <span>既に取り込み済みの曲</span>
                  <select
                    className="ds-select ds-mono"
                    value={optExistingPolicy}
                    onChange={(e) => setOptExistingPolicy(e.target.value as 'skip' | 'overwrite')}
                  >
                    <option value="skip">スキップ（既存を保持）</option>
                    <option value="overwrite">上書きして再取得</option>
                  </select>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span>タグバージョン (MP3/WAV)</span>
                  <select
                    className="ds-select ds-mono"
                    value={steId3Version}
                    onChange={(e) => setSteId3Version(e.target.value as 'id3v23' | 'id3v24' | 'keep')}
                  >
                    <option value="id3v23">ID3v2.3（標準・推奨）</option>
                    <option value="id3v24">ID3v2.4（UTF-8）</option>
                    <option value="keep">既存形式を維持</option>
                  </select>
                </div>
                <p className="text-[10.5px] leading-relaxed m-0" style={{ color: 'var(--ink-muted)' }}>
                  ※ FLAC は仕様上 Vorbis Comment 固定です。MP3/WAV 取り込み・編集時に上記 ID3 設定が適用されます。
                </p>
                <div className="flex items-center justify-between gap-2">
                  <span>Sort(読み) 自動生成形式</span>
                  <select
                    className="ds-select ds-mono"
                    value={optSortScript}
                    onChange={(e) => setOptSortScript(e.target.value as 'hiragana' | 'katakana')}
                  >
                    <option value="hiragana">全角ひらがな（標準・推奨）</option>
                    <option value="katakana">全角カタカナ</option>
                  </select>
                </div>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>Wikipedia日本語版で難読アーティスト読み補完</span>
                  <input
                    type="checkbox"
                    checked={optSortUseWiki}
                    onChange={(e) => setOptSortUseWiki(e.target.checked)}
                    className="accent-[var(--laser)]"
                  />
                </label>
                <div className="flex items-center justify-between gap-2">
                  <span>FLAC 並列スレッド (-j)</span>
                  <select className="ds-select ds-mono" value={threads} onChange={(e) => setThreads(Number(e.target.value))}>
                    <option value={8}>8 スレッド</option>
                    <option value={4}>4 スレッド</option>
                    <option value={2}>2 スレッド</option>
                  </select>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span title="空欄時は実測済みまたはドライブDBの自動値を使用。市販音楽CDを1枚入れて「自動検出」を押すと正確な値を実測保存できます">
                    Read Offset 補正
                  </span>
                  <div className="flex items-center gap-1.5">
                    <input
                      className="ds-input ds-mono w-24 text-right"
                      placeholder={
                        activeDriveObj
                          ? typeof driveOffsets[activeDriveObj.label] === 'number'
                            ? `実測 (${driveOffsets[activeDriveObj.label] >= 0 ? '+' : ''}${driveOffsets[activeDriveObj.label]})`
                            : `DB (${activeDriveObj.readOffset >= 0 ? '+' : ''}${activeDriveObj.readOffset})`
                          : '自動'
                      }
                      value={optReadOffsetOverride}
                      onChange={(e) => setOptReadOffsetOverride(e.target.value)}
                    />
                    <button
                      className="ds-btn ds-btn-subtle text-[11px] h-7 px-2 shrink-0"
                      disabled={!selectedDrive || calibratingOffset || ripping}
                      onClick={handleCalibrateDriveOffset}
                      title="挿入中の市販音楽CDからドライブの正確な Read Offset を自動検出して保存します"
                    >
                      {calibratingOffset ? '検出中...' : '自動検出'}
                    </button>
                  </div>
                </div>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>CD挿入を自動検知して読込</span>
                  <input type="checkbox" checked={optAutoDetectCd} onChange={(e) => setOptAutoDetectCd(e.target.checked)} className="accent-[var(--laser)]" />
                </label>
                <div className="flex items-center justify-between gap-2">
                  <span>マルチディスク出力構成</span>
                  <select
                    className="ds-select ds-mono"
                    value={optMultiDiscMode}
                    onChange={(e) => setOptMultiDiscMode(e.target.value as 'subfolder' | 'prefix' | 'normal')}
                  >
                    <option value="subfolder">Disc 1 / Disc 2 サブフォルダ</option>
                    <option value="prefix">同一フォルダ (1-01 連番)</option>
                    <option value="normal">通常パターンのみ</option>
                  </select>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span>歌詞取得形式 (LRCLIB)</span>
                  <select
                    className="ds-select ds-mono"
                    value={optLyricsSynced ? 'synced' : 'plain'}
                    onChange={(e) => setOptLyricsSynced(e.target.value === 'synced')}
                  >
                    <option value="plain">通常歌詞（標準）</option>
                    <option value="synced">同期歌詞 (.lrc タイムスタンプ付)</option>
                  </select>
                </div>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>完了時にトレイ自動排出</span>
                  <input type="checkbox" checked={optAutoEject} onChange={(e) => setOptAutoEject(e.target.checked)} className="accent-[var(--laser)]" />
                </label>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>CUEシート (.cue) を自動生成</span>
                  <input type="checkbox" checked={optWriteCue} onChange={(e) => setOptWriteCue(e.target.checked)} className="accent-[var(--laser)]" />
                </label>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>AccurateRip v2 + セキュア再読込</span>
                  <input type="checkbox" checked={optAccurateRip} onChange={(e) => setOptAccurateRip(e.target.checked)} className="accent-[var(--laser)]" />
                </label>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>ReplayGain タグを付与 (FLAC · 既定OFF)</span>
                  <input type="checkbox" checked={optReplayGain} onChange={(e) => setOptReplayGain(e.target.checked)} className="accent-[var(--laser)]" />
                </label>
                <p className="text-[10.5px] leading-relaxed m-0" style={{ color: 'var(--ink-muted)' }}>
                  ※ ReplayGain はデフォルト無効です。有効時も音声 PCM 本体には一切触れず、metaflac により音量情報タグ（Vorbis Comment）のみ追記します。
                </p>
                <p className="text-[11px] leading-relaxed m-0" style={{ color: 'var(--ink-tertiary)' }}>
                  ※ 「AR不一致 + Verify ✓」は、FLAC変換自体は完全（破損ゼロ）で、別プレス盤またはドライブの Read Offset 差異によりオンラインDBとCRCが異なる状態です。
                </p>
              </section>

              <div className="h-px" style={{ background: 'var(--hairline)' }} />

              <section className="space-y-2">
                <h3 className="text-[11.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>Windows エクスプローラ連携</h3>
                <label className="flex items-center justify-between cursor-pointer gap-2">
                  <span>フォルダ右クリック「DiscSheet でタグ編集」</span>
                  <input
                    type="checkbox"
                    checked={explorerMenuEnabled}
                    onChange={async (e) => {
                      const next = e.target.checked;
                      try {
                        const actual = await setExplorerMenuEnabledApi(next);
                        setExplorerMenuEnabled(actual);
                        showToast(
                          actual
                            ? 'エクスプローラの右クリックメニューに登録しました'
                            : 'エクスプローラの右クリックメニューから解除しました',
                          'accurate'
                        );
                      } catch (err) {
                        showToast(String(err), 'fault');
                      }
                    }}
                    className="accent-[var(--laser)]"
                  />
                </label>
                <p className="text-[10.5px] leading-relaxed m-0" style={{ color: 'var(--ink-muted)' }}>
                  ※ 管理者権限不要（現在ユーザー HKCU）で安全に登録・解除できます。画面へのフォルダ／ファイル直接ドラッグ＆ドロップも常時対応しています。
                </p>
              </section>

              <div className="h-px" style={{ background: 'var(--hairline)' }} />

              <section className="space-y-2.5">
                <h3 className="text-[11.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>ジャケット最適化</h3>
                <div className="flex items-center justify-between">
                  <span>最大リサイズ解像度</span>
                  <select className="ds-select ds-mono" value={optCoverMaxDim} onChange={(e) => setOptCoverMaxDim(Number(e.target.value))}>
                    <option value={1000}>1000×1000 px（推奨）</option>
                    <option value={1400}>1400×1400 px</option>
                    <option value={0}>リサイズしない</option>
                  </select>
                </div>
                <label className="flex items-center justify-between cursor-pointer">
                  <span>folder.jpg も同時保存</span>
                  <input type="checkbox" checked={optFolderJpg} onChange={(e) => setOptFolderJpg(e.target.checked)} className="accent-[var(--laser)]" />
                </label>
              </section>

              <div className="h-px" style={{ background: 'var(--hairline)' }} />

              <section className="space-y-2">
                <h3 className="text-[11.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>出力フォルダ・命名規則</h3>
                <div className="flex gap-1.5">
                  <input className="ds-input ds-mono flex-1" value={outputBaseDir} onChange={(e) => setOutputBaseDir(e.target.value)} />
                  <button
                    className="ds-btn ds-btn-subtle"
                    onClick={async () => {
                      const d = await pickFolderDialog('出力先フォルダを選択');
                      if (d) setOutputBaseDir(d);
                    }}
                  >
                    参照
                  </button>
                </div>
                <input className="ds-input ds-mono" value={pathPattern} onChange={(e) => setPathPattern(e.target.value)} />
              </section>
            </div>
            <div className="p-3 border-t flex justify-end" style={{ borderColor: 'var(--hairline)' }}>
              <button className="ds-btn ds-btn-primary h-8 text-xs" onClick={() => setSettingsOpen(false)}>完了</button>
            </div>
          </aside>
        </>
      )}

      {/* MANUAL SEARCH MODAL */}
      {searchModalOpen && (
        <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
          <div className="w-full max-w-lg rounded-lg border overflow-hidden" style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}>
            <div className="h-11 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <span className="text-[13px] font-semibold">規格品番 / iTunes JP / MusicBrainz 検索</span>
              <button className="ds-btn px-2" onClick={() => setSearchModalOpen(false)}>✕</button>
            </div>
            <div className="p-4 space-y-3">
              <div className="flex gap-2">
                <input
                  className="ds-input flex-1"
                  placeholder="アルバム名・アーティスト名・規格品番"
                  value={manualQuery}
                  onChange={(e) => setManualQuery(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && runManualSearch()}
                />
                <button className="ds-btn ds-btn-primary h-[29px] text-xs px-3" onClick={runManualSearch} disabled={manualLoading}>
                  {manualLoading ? '検索中...' : '検索'}
                </button>
              </div>
              <div className="space-y-1.5 max-h-64 overflow-y-auto">
                {manualResults.map((m, idx) => (
                  <button
                    key={`${m.releaseId}_${idx}`}
                    className="w-full text-left p-2.5 rounded-md border flex items-center justify-between gap-3 cursor-pointer"
                    style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                    onClick={async () => {
                      setCdPhase('matched');
                      setDbCandidates((prev) => (prev.length === 0 ? [m] : prev));
                      setActiveCandIdx(0);
                      setSearchModalOpen(false);
                      setStatusMsg(`${m.sourceLabel} から「${m.album}」を適用中（ジャケット確認中...）`);
                      await applyCandidate(m, toc);
                      setStatusMsg(`${m.sourceLabel} から「${m.album}」を適用しました`);
                      showToast(`${m.sourceLabel} から「${m.album}」を適用しました`, 'accurate');
                    }}
                  >
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium truncate">{m.album}</div>
                      <div className="text-[11.5px] truncate" style={{ color: 'var(--ink-secondary)' }}>
                        {m.albumArtist} · <span className="ds-mono">{m.year} · {m.tracks.length}曲</span>
                      </div>
                    </div>
                    <span className="shrink-0 text-[11px] ds-mono px-2 py-0.5 rounded" style={{ background: 'var(--laser-soft)', color: 'var(--laser)' }}>
                      {m.sourceLabel}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* COVER SELECTION MODAL (In-App Web Image Search + Music DB + Direct URL) */}
      {coverModalOpen && (
        <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
          <div className="w-full max-w-3xl rounded-lg border overflow-hidden" style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}>
            <div className="h-11 flex items-center justify-between px-4 border-b gap-2" style={{ borderColor: 'var(--hairline)' }}>
              <div className="flex items-center gap-3 min-w-0">
                <span className="text-[13px] font-semibold shrink-0">ジャケットを検索して選択</span>
                <div role="tablist" className="ds-seg">
                  <button
                    role="tab"
                    className="ds-seg-btn"
                    aria-selected={coverModalTab === 'web'}
                    onClick={() => {
                      setCoverModalTab('web');
                      runCoverSearch('web', coverQuery, false);
                    }}
                  >
                    Web画像検索（一覧選択）
                  </button>
                  <button
                    role="tab"
                    className="ds-seg-btn"
                    aria-selected={coverModalTab === 'db'}
                    onClick={() => {
                      setCoverModalTab('db');
                      runCoverSearch('db', coverQuery, true);
                    }}
                  >
                    音楽DB (CAA / iTunes / Deezer)
                  </button>
                </div>
              </div>
              <button className="ds-btn px-2" onClick={() => setCoverModalOpen(false)}>✕</button>
            </div>
            <div className="p-4 space-y-3">
              <div className="flex flex-wrap gap-2">
                <input
                  className="ds-input flex-1 min-w-[220px]"
                  placeholder="検索キーワード（アーティスト名・アルバム名・規格品番など）"
                  value={coverQuery}
                  onChange={(e) => setCoverQuery(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && runCoverSearch(coverModalTab, coverQuery, false)}
                />
                <button
                  className="ds-btn ds-btn-primary h-[29px] text-xs px-3"
                  disabled={coverLoading}
                  onClick={() => runCoverSearch(coverModalTab, coverQuery, false)}
                >
                  {coverLoading ? '検索中...' : '検索'}
                </button>
                <button
                  className="ds-btn ds-btn-subtle h-[29px] text-xs px-2.5"
                  onClick={() => openGoogleImageSearch(coverQuery)}
                  title="外部ブラウザでGoogle画像検索を開く（画像をコピーしてCtrl+Vでも取込可能）"
                >
                  ブラウザでGoogle ↗
                </button>
              </div>

              {coverLoading || coverApplying ? (
                <div className="py-14 flex flex-col items-center justify-center gap-2.5 text-center text-xs" style={{ color: 'var(--laser)' }}>
                  <span className="ds-spinner ds-spinner-lg" />
                  <span>
                    {coverApplying
                      ? '選択した高画質ジャケットを取り込み・最適化中...'
                      : coverModalTab === 'web'
                      ? 'Web画像検索からジャケット候補を読み込み中...'
                      : 'Cover Art Archive・iTunes・Deezer から候補を取得中...'}
                  </span>
                </div>
              ) : coverCandidates.length === 0 ? (
                <div className="py-10 text-center space-y-2 text-xs" style={{ color: 'var(--ink-tertiary)' }}>
                  <div>候補が見つかりませんでした。キーワードを変えるか、もう一方のタブ・画像URL取込をお試しください。</div>
                </div>
              ) : (
                <div className="grid grid-cols-3 sm:grid-cols-4 gap-3 max-h-[360px] overflow-y-auto pr-1">
                  {coverCandidates.map((c, idx) => (
                    <button
                      key={`${c.url}_${idx}`}
                      className="text-left rounded-md border p-1.5 cursor-pointer hover:border-[var(--laser)] transition-colors group"
                      style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                      onClick={() => applyCoverFromUrl(c.url, c.source, c.fallbackUrl)}
                    >
                      <div className="ds-cover-frame aspect-square w-full mb-1.5 relative">
                        {c.dataUrl && <img src={c.dataUrl} alt={c.label} className="w-full h-full object-cover block" />}
                        <div
                          className="absolute inset-0 flex items-center justify-center opacity-0 group-hover:opacity-100 transition-opacity text-[11px] font-semibold"
                          style={{ background: 'rgba(10, 14, 18, 0.65)', color: '#fff' }}
                        >
                          クリックで取り込む
                        </div>
                      </div>
                      <div className="text-[11px] font-medium truncate" title={c.label}>{c.label}</div>
                      <div className="text-[10px] ds-mono truncate" style={{ color: 'var(--ink-tertiary)' }}>
                        {c.source} · {c.width}×{c.height}
                      </div>
                    </button>
                  ))}
                </div>
              )}

              <div className="pt-2 border-t flex flex-wrap items-center gap-2" style={{ borderColor: 'var(--hairline)' }}>
                <input
                  className="ds-input ds-mono flex-1 min-w-[220px] text-[11.5px]"
                  placeholder="または画像URL (https://...) を貼り付けて直接取り込み"
                  value={coverDirectUrl}
                  onChange={(e) => setCoverDirectUrl(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && applyCoverFromUrl(coverDirectUrl, 'URL取込')}
                />
                <button
                  className="ds-btn ds-btn-subtle h-[29px] text-xs px-3"
                  disabled={!coverDirectUrl.trim() || coverApplying}
                  onClick={() => applyCoverFromUrl(coverDirectUrl, 'URL取込')}
                >
                  URLから取込
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* STE FILENAME <-> TAG MODAL */}
      {fnModalOpen && (
        <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
          <div className="w-full max-w-xl rounded-lg border overflow-hidden" style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}>
            <div className="h-11 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <span className="text-[13px] font-semibold">ファイル名 ⇔ タグ 一括変換</span>
              <button className="ds-btn px-2" onClick={() => setFnModalOpen(false)}>✕</button>
            </div>
            <div className="p-4 space-y-3 text-[12.5px]">
              <div className="ds-seg">
                <button className="ds-seg-btn" aria-selected={fnDir === 'to-file'} onClick={() => setFnDir('to-file')}>タグ → ファイル名リネーム</button>
                <button className="ds-seg-btn" aria-selected={fnDir === 'to-tag'} onClick={() => setFnDir('to-tag')}>ファイル名 → タグ抽出</button>
              </div>
              <input className="ds-input ds-mono" value={fnFormat} onChange={(e) => setFnFormat(e.target.value)} />
              <div className="rounded border p-2.5 max-h-44 overflow-y-auto ds-mono text-[11.5px] space-y-1" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                {visibleSteRows.slice(0, 6).map((tr) => {
                  const ext = tr.filename.split('.').pop() || 'flac';
                  const nextName =
                    fnFormat
                      .replace(/%TRACK%/g, sanitizePathPart(tr.num))
                      .replace(/%TITLE%/g, sanitizePathPart(tr.title))
                      .replace(/%ARTIST%/g, sanitizePathPart(tr.artist)) +
                    '.' +
                    ext;
                  return (
                    <div key={tr.id} className="flex items-center justify-between gap-2">
                      <span className="truncate" style={{ color: 'var(--ink-tertiary)' }}>{tr.filename}</span>
                      <span>→</span>
                      <span className="truncate" style={{ color: 'var(--laser)' }}>
                        {fnDir === 'to-file' ? nextName : `#${tr.num} / ${tr.filename.replace(/\.[^.]+$/, '')}`}
                      </span>
                    </div>
                  );
                })}
              </div>
            </div>
            <div className="px-4 py-2.5 border-t flex justify-end gap-2" style={{ borderColor: 'var(--hairline)' }}>
              <button className="ds-btn ds-btn-subtle" onClick={() => setFnModalOpen(false)}>キャンセル</button>
              <button
                className="ds-btn ds-btn-primary h-8 text-xs"
                onClick={() => {
                  updateCells((row) => {
                    const tr = row as SteTrack;
                    if (fnDir === 'to-file') {
                      const ext = tr.filename.split('.').pop() || 'flac';
                      tr.filename =
                        fnFormat
                          .replace(/%TRACK%/g, sanitizePathPart(tr.num))
                          .replace(/%TITLE%/g, sanitizePathPart(tr.title))
                          .replace(/%ARTIST%/g, sanitizePathPart(tr.artist)) +
                        '.' +
                        ext;
                    } else {
                      const base = tr.filename.replace(/\.[^.]+$/, '');
                      const m = base.match(/^(\d+)\s*[-_.\s]\s*(.+)$/);
                      if (m) {
                        tr.num = m[1].padStart(2, '0');
                        tr.title = m[2];
                      }
                    }
                  });
                  setFnModalOpen(false);
                  showToast('変換結果をグリッドに反映しました（Ctrl+Sで実ファイルへ適用）', 'retry');
                }}
              >
                一括反映
              </button>
            </div>
          </div>
        </div>
      )}

      {/* RIP HISTORY & ACCURATERIP LOG MODAL */}
      {logModalOpen && (() => {
        const activeEntry =
          ripHistory.find((h) => h.id === selectedHistoryId) || ripHistory[0] || null;
        const displayLog = activeEntry ? activeEntry.logText : lastLogText;
        return (
          <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
            <div
              className="w-full max-w-4xl h-[78vh] rounded-lg border overflow-hidden flex flex-col"
              style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}
            >
              <div className="h-11 shrink-0 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
                <div className="flex items-center gap-2">
                  <span className="text-[13px] font-semibold">リッピング履歴 &amp; AccurateRip 検証ログ</span>
                  <span className="text-[11px] ds-mono px-1.5 py-0.5 rounded" style={{ background: 'var(--tray-inset)', color: 'var(--ink-secondary)' }}>
                    {ripHistory.length}件保存済
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  {ripHistory.length > 0 && (
                    <button
                      className="ds-btn ds-btn-subtle text-[11px] h-7 px-2"
                      onClick={async () => {
                        await clearRipHistory();
                        setRipHistory([]);
                        setSelectedHistoryId(null);
                        showToast('リッピング履歴をすべて消去しました');
                      }}
                    >
                      全履歴を消去
                    </button>
                  )}
                  <button className="ds-btn px-2" onClick={() => setLogModalOpen(false)}>✕</button>
                </div>
              </div>

              <div className="flex-1 min-h-0 flex flex-col md:flex-row">
                {/* Left Sidebar: Saved Rip Sessions */}
                {ripHistory.length > 0 && (
                  <div
                    className="w-full md:w-[270px] shrink-0 border-b md:border-b-0 md:border-r overflow-y-auto max-h-[28vh] md:max-h-none"
                    style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                  >
                    {ripHistory.map((h) => {
                      const isSel = activeEntry?.id === h.id;
                      const allGood = h.mismatchCount === 0 && h.accurateCount > 0;
                      const hasMismatch = h.mismatchCount > 0;
                      return (
                        <button
                          key={h.id}
                          className="w-full text-left px-3 py-2.5 border-b cursor-pointer transition-colors"
                          style={{
                            background: isSel ? 'var(--laser-soft)' : 'transparent',
                            borderColor: 'var(--hairline)',
                          }}
                          onClick={() => setSelectedHistoryId(h.id)}
                        >
                          <div className="text-[12px] font-semibold truncate" style={{ color: 'var(--ink-primary)' }}>
                            {h.album || '(無題アルバム)'}
                          </div>
                          <div className="text-[11px] truncate mt-0.5" style={{ color: 'var(--ink-secondary)' }}>
                            {h.albumArtist || 'Unknown Artist'}
                          </div>
                          <div className="flex flex-wrap items-center gap-1 mt-1.5 ds-mono text-[10px]">
                            <span
                              className="px-1.5 py-0.5 rounded"
                              style={{
                                background: hasMismatch
                                  ? 'var(--retry-soft)'
                                  : allGood
                                  ? 'var(--accurate-soft)'
                                  : 'var(--hairline-soft)',
                                color: hasMismatch
                                  ? 'var(--retry)'
                                  : allGood
                                  ? 'var(--accurate)'
                                  : 'var(--ink-secondary)',
                              }}
                            >
                              AR {h.accurateCount}/{h.completedTracks}
                              {hasMismatch ? ` · 不一致${h.mismatchCount}` : ''}
                            </span>
                            <span
                              className="px-1.5 py-0.5 rounded"
                              style={{ background: 'var(--accurate-soft)', color: 'var(--accurate)' }}
                            >
                              Verify {h.verifyOkCount}
                            </span>
                            <span style={{ color: 'var(--ink-muted)' }}>{h.codecName}</span>
                          </div>
                          <div className="text-[10px] ds-mono mt-1" style={{ color: 'var(--ink-muted)' }}>
                            {h.timestamp} · Offset {h.readOffset >= 0 ? '+' : ''}{h.readOffset}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}

                {/* Right Pane: Selected Session Detail + Track Table + Full Log */}
                <div className="flex-1 min-w-0 flex flex-col min-h-0">
                  {activeEntry ? (
                    <>
                      <div className="shrink-0 p-3 border-b space-y-2" style={{ borderColor: 'var(--hairline)', background: 'var(--deck-elevated)' }}>
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0">
                            <div className="text-[13.5px] font-semibold truncate">
                              {activeEntry.album || '(無題アルバム)'}
                              {activeEntry.disc ? ` [Disc ${activeEntry.disc}]` : ''}
                            </div>
                            <div className="text-[11.5px] truncate" style={{ color: 'var(--ink-secondary)' }}>
                              {activeEntry.albumArtist} · {activeEntry.timestamp}
                            </div>
                          </div>
                          <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                            <button
                              className="ds-btn ds-btn-subtle text-[11px] h-7 px-2"
                              onClick={() => openFolderInExplorer(activeEntry.outputDir)}
                            >
                              出力先を開く
                            </button>
                            <button
                              className="ds-btn ds-btn-subtle text-[11px] h-7 px-2"
                              onClick={() => {
                                setLogModalOpen(false);
                                openPathsInSte([activeEntry.outputDir]);
                              }}
                            >
                              STEでタグ編集
                            </button>
                            <button
                              className="ds-btn ds-btn-subtle text-[11px] h-7 px-2"
                              onClick={async () => {
                                const updated = await deleteRipHistoryEntry(activeEntry.id);
                                setRipHistory(updated);
                                setSelectedHistoryId(updated[0]?.id ?? null);
                                showToast('選択した履歴を削除しました');
                              }}
                            >
                              削除
                            </button>
                          </div>
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] ds-mono">
                          <div className="flex flex-wrap items-center gap-2" style={{ color: 'var(--ink-secondary)' }}>
                            <span>ドライブ: {activeEntry.driveLabel}</span>
                            <span>Offset: {activeEntry.readOffset >= 0 ? '+' : ''}{activeEntry.readOffset}</span>
                            <span>{activeEntry.codecName}</span>
                            {activeEntry.replayGainApplied && (
                              <span style={{ color: 'var(--accurate)' }}>ReplayGain済</span>
                            )}
                          </div>
                          <div className="flex items-center gap-1">
                            <button
                              className={`ds-btn text-[11px] h-6 px-2 ${historyViewTab === 'tracks' ? 'ds-btn-primary' : 'ds-btn-subtle'}`}
                              onClick={() => setHistoryViewTab('tracks')}
                            >
                              トラック別結果 ({activeEntry.tracks.length})
                            </button>
                            <button
                              className={`ds-btn text-[11px] h-6 px-2 ${historyViewTab === 'log' ? 'ds-btn-primary' : 'ds-btn-subtle'}`}
                              onClick={() => setHistoryViewTab('log')}
                            >
                              詳細ログ (.log)
                            </button>
                          </div>
                        </div>
                      </div>

                      {historyViewTab === 'tracks' ? (
                        <div className="flex-1 overflow-auto" style={{ background: 'var(--tray-inset)' }}>
                          <table className="w-full text-[11.5px] border-collapse">
                            <thead>
                              <tr className="border-b text-left ds-mono text-[10.5px]" style={{ borderColor: 'var(--hairline)', color: 'var(--ink-tertiary)', background: 'var(--deck)' }}>
                                <th className="py-1.5 px-2.5 w-10">#</th>
                                <th className="py-1.5 px-2">タイトル</th>
                                <th className="py-1.5 px-2 w-36">AccurateRip</th>
                                <th className="py-1.5 px-2 w-24">Verify</th>
                                <th className="py-1.5 px-2 w-16 text-right">圧縮率</th>
                              </tr>
                            </thead>
                            <tbody>
                              {activeEntry.tracks.map((tr) => {
                                const arColor =
                                  tr.arStatus === 'accurate'
                                    ? 'var(--accurate)'
                                    : tr.arStatus === 'mismatch'
                                    ? 'var(--retry)'
                                    : 'var(--ink-muted)';
                                const vColor =
                                  tr.verifyStatus === 'ok'
                                    ? 'var(--accurate)'
                                    : tr.verifyStatus === 'fail'
                                    ? 'var(--fault)'
                                    : 'var(--ink-muted)';
                                return (
                                  <tr key={`${activeEntry.id}_${tr.trackNumber}`} className="border-b" style={{ borderColor: 'var(--hairline)' }}>
                                    <td className="py-1.5 px-2.5 ds-mono" style={{ color: 'var(--ink-muted)' }}>{tr.num}</td>
                                    <td className="py-1.5 px-2 truncate max-w-[240px]" title={tr.title}>{tr.title}</td>
                                    <td className="py-1.5 px-2 ds-mono font-medium" style={{ color: arColor }}>{tr.arText || '—'}</td>
                                    <td className="py-1.5 px-2 ds-mono font-medium" style={{ color: vColor }}>{tr.verifyText || '—'}</td>
                                    <td className="py-1.5 px-2 ds-mono text-right" style={{ color: 'var(--ink-secondary)' }}>{tr.ratio || '—'}</td>
                                  </tr>
                                );
                              })}
                            </tbody>
                          </table>
                        </div>
                      ) : (
                        <pre className="flex-1 p-4 text-[11.5px] ds-mono overflow-auto leading-relaxed m-0" style={{ background: 'var(--tray-inset)', color: 'var(--ink-secondary)' }}>
                          {displayLog}
                        </pre>
                      )}
                    </>
                  ) : (
                    <pre className="flex-1 p-4 text-[11.5px] ds-mono overflow-auto leading-relaxed m-0" style={{ background: 'var(--tray-inset)', color: 'var(--ink-secondary)' }}>
                      {displayLog || 'リッピング履歴はまだありません'}
                    </pre>
                  )}
                </div>
              </div>

              <div className="shrink-0 px-4 py-2.5 border-t flex justify-between items-center gap-2" style={{ borderColor: 'var(--hairline)' }}>
                <span className="text-[10.5px] ds-mono truncate" style={{ color: 'var(--ink-muted)' }}>
                  保存先: %APPDATA%\DiscSheet\rip_history.json（最大200件自動保持 · 各アルバムフォルダにも .log 保存）
                </span>
                <div className="flex items-center gap-2 shrink-0">
                  <button
                    className="ds-btn ds-btn-subtle"
                    disabled={!displayLog}
                    onClick={() => {
                      navigator.clipboard?.writeText(displayLog);
                      showToast('ログをコピーしました');
                    }}
                  >
                    ログをコピー
                  </button>
                  <button className="ds-btn ds-btn-primary h-8 text-xs" onClick={() => setLogModalOpen(false)}>閉じる</button>
                </div>
              </div>
            </div>
          </div>
        );
      })()}

      {/* OPTICAL DRIVE HARDWARE DETAILS MODAL */}
      {driveModalOpen && activeDriveObj && (
        <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
          <div className="w-full max-w-xl rounded-lg border overflow-hidden" style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}>
            <div className="h-11 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <span className="text-[13px] font-semibold">光学ドライブ詳細情報 ({activeDriveObj.letter}\)</span>
              <button className="ds-btn px-2" onClick={() => setDriveModalOpen(false)}>✕</button>
            </div>
            <div className="p-4 space-y-3 text-[12px] max-h-[75vh] overflow-y-auto">
              {/* Header Identity Card */}
              <div className="p-3 rounded-md border space-y-1" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                <div className="flex items-center justify-between gap-2">
                  <span className="font-semibold text-[13.5px]">{activeDriveObj.label}</span>
                  {activeDriveObj.firmware && (
                    <span className="text-[11px] ds-mono px-2 py-0.5 rounded" style={{ background: 'var(--laser-soft)', color: 'var(--laser)' }}>
                      FW {activeDriveObj.firmware}
                    </span>
                  )}
                </div>
                <div className="text-[11px] ds-mono flex flex-wrap gap-x-3 gap-y-0.5" style={{ color: 'var(--ink-secondary)' }}>
                  <span>ドライブ: {activeDriveObj.letter}\</span>
                  {activeDriveObj.vendor && <span>メーカー: {activeDriveObj.vendor}</span>}
                  {activeDriveObj.product && <span>型番: {activeDriveObj.product}</span>}
                  {activeDriveObj.serialNumber && <span>S/N: {activeDriveObj.serialNumber}</span>}
                </div>
              </div>

              {/* Hardware Specs Grid */}
              <div className="grid grid-cols-2 gap-2 ds-mono text-[11.5px]">
                <div className="p-2 rounded border" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[10px]" style={{ color: 'var(--ink-tertiary)' }}>接続インターフェース</div>
                  <div className="font-semibold mt-0.5">{activeDriveObj.busType || '取得不可'}</div>
                </div>
                <div className="p-2 rounded border" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[10px]" style={{ color: 'var(--ink-tertiary)' }}>ローディング方式</div>
                  <div className="font-semibold mt-0.5">{activeDriveObj.loadingMechanism || '取得不可'}</div>
                </div>
                <div className="p-2 rounded border" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[10px]" style={{ color: 'var(--ink-tertiary)' }}>内蔵キャッシュバッファ</div>
                  <div className="font-semibold mt-0.5">
                    {activeDriveObj.bufferKb && activeDriveObj.bufferKb > 0
                      ? `${activeDriveObj.bufferKb.toLocaleString()} KB`
                      : '取得不可'}
                  </div>
                </div>
                <div className="p-2 rounded border" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[10px]" style={{ color: 'var(--ink-tertiary)' }}>最大読込速度 (CD)</div>
                  <div className="font-semibold mt-0.5">
                    {activeDriveObj.maxReadSpeedX && activeDriveObj.maxReadSpeedX > 0
                      ? `${activeDriveObj.maxReadSpeedX}x (${activeDriveObj.maxReadSpeedKbps?.toLocaleString()} KB/s)`
                      : '取得不可'}
                  </div>
                </div>
                <div className="p-2 rounded border" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[10px]" style={{ color: 'var(--ink-tertiary)' }}>挿入中のメディア</div>
                  <div className="font-semibold mt-0.5" style={{ color: activeDriveObj.hasAudioCd ? 'var(--accurate)' : 'var(--ink-primary)' }}>
                    {activeDriveObj.currentMedia || (activeDriveObj.hasAudioCd ? '音楽CD' : 'メディア未挿入')}
                    {activeDriveObj.hasAudioCd ? ` (${activeDriveObj.trackCount}曲)` : ''}
                  </div>
                </div>
                <div className="p-2 rounded border" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[10px]" style={{ color: 'var(--ink-tertiary)' }}>AccurateRip Read Offset</div>
                  <div className="font-semibold mt-0.5 flex items-center justify-between gap-1">
                    <span
                      style={{
                        color:
                          optReadOffsetOverride.trim() !== '' ||
                          typeof driveOffsets[activeDriveObj.label] === 'number' ||
                          activeDriveObj.offsetVerified
                            ? 'var(--accurate)'
                            : 'var(--retry)',
                      }}
                    >
                      {optReadOffsetOverride.trim() !== ''
                        ? `${Number(optReadOffsetOverride) >= 0 ? '+' : ''}${optReadOffsetOverride} samples (手動)`
                        : typeof driveOffsets[activeDriveObj.label] === 'number'
                        ? `${driveOffsets[activeDriveObj.label] >= 0 ? '+' : ''}${driveOffsets[activeDriveObj.label]} samples (実測済 ✓)`
                        : `${activeDriveObj.readOffset >= 0 ? '+' : ''}${activeDriveObj.readOffset} samples (${activeDriveObj.offsetVerified ? 'DB登録済' : '未登録/既定'})`}
                    </span>
                  </div>
                </div>
              </div>

              {/* AccurateRip Read Offset Auto-Calibration Box */}
              <div className="p-2.5 rounded-md border space-y-1.5" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="text-[11px] font-semibold" style={{ color: 'var(--ink-primary)' }}>
                      Read Offset 自動キャリブレーション（AR不一致対策）
                    </div>
                    <div className="text-[10.5px]" style={{ color: 'var(--ink-tertiary)' }}>
                      市販の音楽CDを1枚入れた状態で実行すると、このドライブの正確な Read Offset を実測して機種別に自動保存します。
                    </div>
                  </div>
                  <button
                    className="ds-btn ds-btn-primary h-7 text-[11px] px-2.5 shrink-0"
                    disabled={!selectedDrive || calibratingOffset || ripping}
                    onClick={handleCalibrateDriveOffset}
                  >
                    {calibratingOffset ? '検出中...' : 'Read Offset 自動検出'}
                  </button>
                </div>
                {calibrationResult && (
                  <div
                    className="px-2.5 py-1.5 rounded text-[11px] ds-mono"
                    style={{ background: 'var(--accurate-soft)', color: 'var(--accurate)' }}
                  >
                    ✓ {calibrationResult.message}（保存済み）
                  </div>
                )}
              </div>

              {/* CD-DA & Multi-Session / CD-Extra Capabilities (SCSI Mode Page 0x2A + GET CONFIGURATION) */}
              <div className="p-2.5 rounded-md border space-y-2" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                <div className="text-[11px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>
                  CD-DA / マルチセッション (CD-Extra) 対応診断 (SCSI MMC)
                </div>

                {/* Overall Multi-Session / CD-DA Diagnostic Summary */}
                {(() => {
                  const msOk = activeDriveObj.multiSessionSupported === true;
                  const cddaOk = activeDriveObj.cddaSupported !== false;
                  const asOk = activeDriveObj.accurateStream === true;
                  const known =
                    activeDriveObj.multiSessionSupported !== null &&
                    activeDriveObj.multiSessionSupported !== undefined;
                  const summary = !known
                    ? 'SCSI 機能情報を取得中、または OS 制限により一部未取得です（通常の CD-DA 読込は動作します）'
                    : msOk && cddaOk && asOk
                    ? '✓ CD-Extra / マルチセッション盤の Session 1 CD-DA 領域を正確に読み込み可能なドライブです'
                    : msOk && cddaOk
                    ? '✓ マルチセッション / CD-Extra の CD-DA 読込に対応しています'
                    : '△ マルチセッション対応フラグが非対応となっています（通常の単一セッション音楽 CD は読込可能）';
                  const tone = !known
                    ? { bg: 'var(--hairline-soft)', fg: 'var(--ink-secondary)' }
                    : msOk && cddaOk
                    ? { bg: 'var(--accurate-soft)', fg: 'var(--accurate)' }
                    : { bg: 'var(--retry-soft)', fg: 'var(--retry)' };
                  return (
                    <div
                      className="px-2.5 py-1.5 rounded text-[11px] leading-relaxed"
                      style={{ background: tone.bg, color: tone.fg }}
                    >
                      {summary}
                    </div>
                  );
                })()}

                <div className="grid grid-cols-2 sm:grid-cols-3 gap-1.5 ds-mono text-[11px]">
                  {[
                    {
                      label: 'マルチセッション (CD-Extra)',
                      val: activeDriveObj.multiSessionSupported,
                      tip: 'Blue Book (CD-Extra) 等のマルチセッション盤で Session 1 の音楽領域とデータ領域を分離して認識する機能',
                    },
                    {
                      label: 'Full TOC (S1厳密取得)',
                      val: activeDriveObj.fullTocSupported,
                      tip: 'IOCTL_CDROM_READ_TOC_EX (Format 0x02) により第1セッションの正確な Lead-Out を取得できるか（CD挿入時に判定・未対応時は 11400 セクタ規約で自動補正）',
                    },
                    {
                      label: 'CD-DA デジタル抽出',
                      val: activeDriveObj.cddaSupported,
                      tip: 'オーディオCDのデジタルPCM読み出しコマンド対応',
                    },
                    {
                      label: 'Accurate Stream',
                      val: activeDriveObj.accurateStream,
                      tip: 'CDDA 読込時にジッタ補正なしで正確なストリーム位置を維持できる機能',
                    },
                    {
                      label: 'C2 エラーポインタ',
                      val: activeDriveObj.c2Pointers,
                      tip: 'ドライブ側で読み取りエラー箇所をハードウェア検出して通知する機能',
                    },
                    {
                      label: 'CD-Text 読取',
                      val: activeDriveObj.cdTextSupported,
                      tip: 'SCSI Feature 0x001E: CD 盤面の CD-Text メタデータ読取対応',
                    },
                    {
                      label: 'R-W サブチャンネル',
                      val: activeDriveObj.rwSubchannel,
                      tip: 'サブコード情報の読み出し対応',
                    },
                    {
                      label: 'ISRC 読取',
                      val: activeDriveObj.isrcSupported,
                      tip: 'トラック固有の国際標準レコーディングコード読取対応',
                    },
                    {
                      label: 'UPC / MCN 読取',
                      val: activeDriveObj.upcSupported,
                      tip: 'ディスクのメディアカタログ番号読取対応',
                    },
                  ].map((cap) => {
                    const text =
                      cap.val === true
                        ? '対応 ✓'
                        : cap.val === false
                        ? '非対応'
                        : cap.label.startsWith('Full TOC') && !activeDriveObj.hasAudioCd
                        ? 'CD未挿入'
                        : '未取得';
                    const tone =
                      cap.val === true
                        ? { bg: 'var(--accurate-soft)', fg: 'var(--accurate)' }
                        : cap.val === false
                        ? { bg: 'var(--hairline)', fg: 'var(--ink-muted)' }
                        : { bg: 'var(--hairline-soft)', fg: 'var(--ink-tertiary)' };
                    return (
                      <div
                        key={cap.label}
                        className="px-2 py-1.5 rounded border flex items-center justify-between gap-1"
                        style={{ background: 'var(--deck)', borderColor: 'var(--hairline)' }}
                        title={cap.tip}
                      >
                        <span className="truncate">{cap.label}</span>
                        <span className="px-1.5 py-0.5 rounded text-[10px] shrink-0" style={{ background: tone.bg, color: tone.fg }}>
                          {text}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* Supported Media Profiles */}
              {activeDriveObj.supportedMedia && activeDriveObj.supportedMedia.length > 0 && (
                <div className="p-2.5 rounded-md border space-y-1.5" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                  <div className="text-[11px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>
                    対応メディアプロファイル
                  </div>
                  <div className="flex flex-wrap gap-1.5 ds-mono text-[10.5px]">
                    {activeDriveObj.supportedMedia.map((m) => (
                      <span
                        key={m}
                        className="px-2 py-0.5 rounded border"
                        style={{ background: 'var(--deck)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}
                      >
                        {m}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              {toc && (
                <div className="p-2.5 rounded-md border space-y-1 ds-mono text-[11px]" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10.5px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>挿入中ディスク構造・識別子</span>
                    <span
                      className="px-1.5 py-0.5 rounded text-[10px]"
                      style={{
                        background: toc.isMultisession ? 'var(--accurate-soft)' : 'var(--laser-soft)',
                        color: toc.isMultisession ? 'var(--accurate)' : 'var(--laser)',
                      }}
                    >
                      {toc.discTypeLabel || 'Audio CD (CD-DA)'}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-x-4 gap-y-0.5">
                    <span>セッション数: {toc.sessionCount || 1}</span>
                    <span>音楽トラック: {toc.tracks.length}曲</span>
                    <span>データトラック: {toc.dataTrackCount || 0}件{(toc.dataTrackCount ?? 0) > 0 ? ' (自動除外)' : ''}</span>
                  </div>
                  <div className="flex flex-wrap gap-x-4 gap-y-0.5">
                    <span>CDDB ID: {toc.cddbDiscId}</span>
                    <span>MB DiscID: {toc.mbDiscId}</span>
                    <span>Session 1 Leadout LBA: {toc.leadoutLba}</span>
                  </div>
                </div>
              )}
            </div>
            <div className="px-4 py-2.5 border-t flex flex-wrap items-center justify-between gap-2" style={{ borderColor: 'var(--hairline)' }}>
              <div className="flex items-center gap-2">
                <button
                  className="ds-btn ds-btn-subtle text-xs"
                  onClick={() => {
                    setDriveModalOpen(false);
                    setSettingsOpen(true);
                  }}
                >
                  Read Offset を手動設定...
                </button>
                <button
                  className="ds-btn ds-btn-subtle text-xs"
                  onClick={() => {
                    setDriveModalOpen(false);
                    openDiscInspector(activeDriveObj.letter);
                  }}
                >
                  ディスク素性を見る...
                </button>
              </div>
              <div className="flex items-center gap-2">
                <button
                  className="ds-btn ds-btn-subtle text-xs"
                  onClick={() => {
                    const lines = [
                      `Drive: ${activeDriveObj.letter}\\ ${activeDriveObj.label}`,
                      `Vendor: ${activeDriveObj.vendor || '-'} | Product: ${activeDriveObj.product || '-'} | Firmware: ${activeDriveObj.firmware || '-'}`,
                      `Bus: ${activeDriveObj.busType || '-'} | Mechanism: ${activeDriveObj.loadingMechanism || '-'} | Buffer: ${activeDriveObj.bufferKb || 0} KB`,
                      `Max Read Speed: ${activeDriveObj.maxReadSpeedX || 0}x (${activeDriveObj.maxReadSpeedKbps || 0} KB/s)`,
                      `AccurateRip Offset: ${activeDriveObj.readOffset >= 0 ? '+' : ''}${activeDriveObj.readOffset} (${activeDriveObj.offsetVerified ? 'DB Verified' : 'Default'})`,
                      `Features: MultiSession=${activeDriveObj.multiSessionSupported}, FullTOC=${activeDriveObj.fullTocSupported}, AccurateStream=${activeDriveObj.accurateStream}, C2=${activeDriveObj.c2Pointers}, CD-DA=${activeDriveObj.cddaSupported}, CD-Text=${activeDriveObj.cdTextSupported}, R-W=${activeDriveObj.rwSubchannel}, ISRC=${activeDriveObj.isrcSupported}, UPC=${activeDriveObj.upcSupported}`,
                      `Current Media: ${activeDriveObj.currentMedia || '-'}`,
                      `Supported Media: ${(activeDriveObj.supportedMedia || []).join(', ') || '-'}`,
                    ];
                    navigator.clipboard?.writeText(lines.join('\n'));
                    showToast('ドライブ詳細情報をコピーしました', 'accurate');
                  }}
                >
                  情報をコピー
                </button>
                <button
                  className="ds-btn ds-btn-subtle text-xs"
                  onClick={async () => {
                    const updated = await listOpticalDrives();
                    setDrives(updated);
                    showToast('ドライブ情報を再取得しました', 'accurate');
                  }}
                >
                  再取得
                </button>
                <button className="ds-btn ds-btn-primary h-8 text-xs" onClick={() => setDriveModalOpen(false)}>
                  閉じる
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* DISC INSPECTOR MODAL (CD / CD-Extra / Mixed Mode / Game / DVD / Blu-ray / Blank) */}
      {discInspectorOpen && (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center p-4"
          style={{ background: 'rgba(0,0,0,0.56)' }}
          onClick={(e) => {
            if (e.target === e.currentTarget) setDiscInspectorOpen(false);
          }}
        >
          <div
            className="w-full max-w-3xl max-h-[88vh] flex flex-col rounded-lg border overflow-hidden"
            style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}
          >
            <div className="h-11 shrink-0 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <div className="flex items-center gap-2 min-w-0">
                <span className="text-[13px] font-semibold shrink-0">ディスク素性インスペクタ</span>
                <span className="text-[11px] ds-mono truncate" style={{ color: 'var(--ink-tertiary)' }}>
                  {discInspectData
                    ? `${discInspectData.driveLetter}\\ ${discInspectData.driveLabel}`
                    : selectedDrive
                    ? `${selectedDrive}\\`
                    : ''}
                </span>
              </div>
              <button className="ds-btn h-7 px-2 text-xs" onClick={() => setDiscInspectorOpen(false)}>
                ✕
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-4 space-y-3 text-xs">
              {discInspectLoading ? (
                <div className="py-12 flex flex-col items-center justify-center gap-2.5" style={{ color: 'var(--ink-secondary)' }}>
                  <span className="ds-spinner" />
                  <span className="ds-mono text-[12px]">光学ドライブの物理プロファイル・TOC・ファイルシステムを検査中...</span>
                </div>
              ) : discInspectError ? (
                <div
                  className="p-3 rounded-md border text-[12px]"
                  style={{ background: 'var(--fault-soft)', borderColor: 'var(--fault)', color: 'var(--fault)' }}
                >
                  {discInspectError}
                </div>
              ) : discInspectData ? (
                (() => {
                  const d = discInspectData;
                  const fmtBytes = (b: number) => {
                    if (!b || b <= 0) return '-';
                    if (b >= 1024 ** 3) return `${(b / 1024 ** 3).toFixed(2)} GB`;
                    if (b >= 1024 ** 2) return `${(b / 1024 ** 2).toFixed(1)} MB`;
                    return `${(b / 1024).toFixed(0)} KB`;
                  };
                  const badgeTone = !d.mediaPresent
                    ? { bg: 'var(--hairline-soft)', fg: 'var(--ink-muted)', label: '未挿入' }
                    : d.isAudioRippable
                    ? { bg: 'var(--accurate-soft)', fg: 'var(--accurate)', label: '音楽CD · 取込可能 ✓' }
                    : { bg: 'var(--retry-soft)', fg: 'var(--retry)', label: '非音楽メディア · 取込対象外' };

                  return (
                    <>
                      {/* Hero Verdict Card */}
                      <div
                        className="p-3 rounded-md border space-y-2"
                        style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex flex-wrap items-center gap-2 min-w-0">
                            <span
                              className="px-2 py-0.5 rounded text-[11px] font-semibold ds-mono shrink-0"
                              style={{ background: badgeTone.bg, color: badgeTone.fg }}
                            >
                              {badgeTone.label}
                            </span>
                            <span className="text-[14px] font-semibold truncate">{d.discTitle}</span>
                            {d.volumeLabel && (
                              <span
                                className="px-1.5 py-0.5 rounded border text-[11px] ds-mono"
                                style={{ background: 'var(--deck)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}
                              >
                                {d.volumeLabel}
                              </span>
                            )}
                          </div>
                          <span className="text-[11px] ds-mono shrink-0" style={{ color: 'var(--ink-tertiary)' }}>
                            {d.mediaProfile} · {d.discStatus}
                          </span>
                        </div>
                        <div className="text-[12px] leading-relaxed" style={{ color: 'var(--ink-secondary)' }}>
                          {d.discExplanation}
                        </div>
                        {d.detectedFeatures.length > 0 && (
                          <div className="flex flex-wrap gap-1.5 pt-0.5">
                            {d.detectedFeatures.map((feat, idx) => (
                              <span
                                key={idx}
                                className="px-2 py-0.5 rounded border text-[10.5px] ds-mono"
                                style={{
                                  background: 'var(--deck)',
                                  borderColor: feat.includes('Pre-emphasis') || feat.includes('CCCD')
                                    ? 'var(--retry)'
                                    : 'var(--hairline)',
                                  color: feat.includes('Pre-emphasis') || feat.includes('CCCD')
                                    ? 'var(--retry)'
                                    : 'var(--ink-secondary)',
                                }}
                              >
                                {feat}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>

                      {/* 2-Column Technical Specs */}
                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                        {/* Left: Physical Media */}
                        <div
                          className="p-3 rounded-md border space-y-1.5"
                          style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                        >
                          <div className="text-[11px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>
                            物理メディア・構造
                          </div>
                          <div className="space-y-1 ds-mono text-[11.5px]">
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>MMC プロファイル</span>
                              <span>{d.mediaProfile} ({d.mediaFamily})</span>
                            </div>
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>ディスク状態</span>
                              <span>{d.discStatus}</span>
                            </div>
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>書換対応 (RW/RE)</span>
                              <span>{d.erasable === null ? '-' : d.erasable ? '書換可能' : '追記/読取専用'}</span>
                            </div>
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>セッション / トラック</span>
                              <span>
                                S:{d.sessionCount} · 音声:{d.audioTrackCount} · データ:{d.dataTrackCount}
                              </span>
                            </div>
                            {d.totalDurationStr && (
                              <div className="flex justify-between gap-2">
                                <span style={{ color: 'var(--ink-tertiary)' }}>総再生時間 (CD-DA)</span>
                                <span>{d.totalDurationStr}</span>
                              </div>
                            )}
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>容量 / 使用量</span>
                              <span>{fmtBytes(d.totalCapacityBytes)}</span>
                            </div>
                            {d.atipManufacturer && (
                              <div className="pt-1 mt-1 border-t space-y-0.5" style={{ borderColor: 'var(--hairline)' }}>
                                <div className="flex justify-between gap-2">
                                  <span style={{ color: 'var(--ink-tertiary)' }}>ATIP 製造元</span>
                                  <span style={{ color: 'var(--laser)' }}>{d.atipManufacturer}</span>
                                </div>
                                {d.atipLeadIn && (
                                  <div className="flex justify-between gap-2 text-[10.5px]">
                                    <span style={{ color: 'var(--ink-tertiary)' }}>ATIP Lead-In / 色素</span>
                                    <span className="truncate">{d.atipLeadIn}</span>
                                  </div>
                                )}
                                {d.atipDiscType && (
                                  <div className="text-[10.5px] text-right" style={{ color: 'var(--ink-secondary)' }}>
                                    {d.atipDiscType}
                                  </div>
                                )}
                              </div>
                            )}
                          </div>
                        </div>

                        {/* Right: Identifiers & Data Filesystem */}
                        <div
                          className="p-3 rounded-md border space-y-1.5"
                          style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                        >
                          <div className="text-[11px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>
                            識別子・メタデータ / データ領域
                          </div>
                          <div className="space-y-1 ds-mono text-[11.5px]">
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>MCN / UPC バーコード</span>
                              <span>{d.mcnUpc || 'なし'}</span>
                            </div>
                            <div className="flex justify-between gap-2">
                              <span style={{ color: 'var(--ink-tertiary)' }}>CD-TEXT</span>
                              <span>
                                {d.hasCdText
                                  ? [d.cdTextTitle, d.cdTextPerformer].filter(Boolean).join(' / ') || '収録あり'
                                  : 'なし'}
                              </span>
                            </div>
                            {d.cddbDiscId && (
                              <div className="flex justify-between gap-2">
                                <span style={{ color: 'var(--ink-tertiary)' }}>CDDB DiscID</span>
                                <span>{d.cddbDiscId}</span>
                              </div>
                            )}
                            {d.mbDiscId && (
                              <div className="flex justify-between gap-2">
                                <span style={{ color: 'var(--ink-tertiary)' }}>MusicBrainz ID</span>
                                <span className="truncate max-w-[190px]" title={d.mbDiscId}>{d.mbDiscId}</span>
                              </div>
                            )}
                            {d.arId1 !== null && d.arId2 !== null && (
                              <div className="flex justify-between gap-2">
                                <span style={{ color: 'var(--ink-tertiary)' }}>AccurateRip ID</span>
                                <span>
                                  {d.arId1.toString(16).padStart(8, '0')} / {d.arId2.toString(16).padStart(8, '0')}
                                </span>
                              </div>
                            )}
                            {(d.volumeLabel || d.fileSystem) && (
                              <div className="pt-1 mt-1 border-t space-y-1" style={{ borderColor: 'var(--hairline)' }}>
                                <div className="flex justify-between gap-2">
                                  <span style={{ color: 'var(--ink-tertiary)' }}>ボリューム名</span>
                                  <span>{d.volumeLabel || '(未設定)'}</span>
                                </div>
                                <div className="flex justify-between gap-2">
                                  <span style={{ color: 'var(--ink-tertiary)' }}>ファイルシステム</span>
                                  <span>{d.fileSystem || '-'}</span>
                                </div>
                              </div>
                            )}
                          </div>
                        </div>
                      </div>

                      {/* Root Files / Folders on Data Volume */}
                      {d.rootEntries.length > 0 && (
                        <div
                          className="p-3 rounded-md border space-y-1.5"
                          style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                        >
                          <div className="text-[11px] font-semibold" style={{ color: 'var(--ink-tertiary)' }}>
                            データ領域 ルート構成（上位 {d.rootEntries.length} 件）
                          </div>
                          <div className="flex flex-wrap gap-1.5 ds-mono text-[10.5px]">
                            {d.rootEntries.map((name) => (
                              <span
                                key={name}
                                className="px-2 py-0.5 rounded border"
                                style={{ background: 'var(--deck)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}
                              >
                                {name}
                              </span>
                            ))}
                          </div>
                        </div>
                      )}

                      {/* Full Track Map (Audio + Data + Control Flags) */}
                      {d.tracks.length > 0 && (
                        <div
                          className="rounded-md border overflow-hidden"
                          style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                        >
                          <div
                            className="px-3 py-1.5 border-b flex items-center justify-between text-[11px] font-semibold"
                            style={{ borderColor: 'var(--hairline)', color: 'var(--ink-tertiary)' }}
                          >
                            <span>全セッション・全トラックマップ（データトラック＆TOCフラグ含む）</span>
                            <span className="ds-mono font-normal">
                              計 {d.tracks.length} トラック
                            </span>
                          </div>
                          <div className="max-h-60 overflow-y-auto">
                            <table className="w-full text-left border-collapse ds-mono text-[11px]">
                              <thead>
                                <tr className="border-b" style={{ borderColor: 'var(--hairline)', color: 'var(--ink-tertiary)' }}>
                                  <th className="py-1.5 px-2.5 font-medium">Tr</th>
                                  <th className="py-1.5 px-2 font-medium">Sess</th>
                                  <th className="py-1.5 px-2 font-medium">種別</th>
                                  <th className="py-1.5 px-2 font-medium">開始 MSF</th>
                                  <th className="py-1.5 px-2 font-medium">LBA 範囲</th>
                                  <th className="py-1.5 px-2 font-medium text-right">時間</th>
                                  <th className="py-1.5 px-2 font-medium text-right">サイズ</th>
                                  <th className="py-1.5 px-2.5 font-medium">TOC フラグ</th>
                                </tr>
                              </thead>
                              <tbody>
                                {d.tracks.map((tr) => (
                                  <tr
                                    key={tr.trackNumber}
                                    className="border-b last:border-b-0"
                                    style={{
                                      borderColor: 'var(--hairline-soft)',
                                      background: tr.kind === 'data' ? 'var(--retry-soft)' : 'transparent',
                                    }}
                                  >
                                    <td className="py-1 px-2.5 font-semibold">
                                      {String(tr.trackNumber).padStart(2, '0')}
                                    </td>
                                    <td className="py-1 px-2">S{tr.session}</td>
                                    <td className="py-1 px-2">
                                      <span
                                        className="px-1.5 py-0.5 rounded text-[10px]"
                                        style={{
                                          background: tr.kind === 'audio' ? 'var(--accurate-soft)' : 'var(--deck)',
                                          color: tr.kind === 'audio' ? 'var(--accurate)' : 'var(--retry)',
                                        }}
                                      >
                                        {tr.kind === 'audio' ? '♪ 音声' : '▤ データ'}
                                      </span>
                                    </td>
                                    <td className="py-1 px-2">{tr.startMsf}</td>
                                    <td className="py-1 px-2" style={{ color: 'var(--ink-secondary)' }}>
                                      {tr.startLba}..{tr.endLba}
                                    </td>
                                    <td className="py-1 px-2 text-right">{tr.durationStr}</td>
                                    <td className="py-1 px-2 text-right">{tr.sizeMb.toFixed(1)} MB</td>
                                    <td className="py-1 px-2.5">
                                      <div className="flex flex-wrap gap-1">
                                        {tr.preEmphasis && (
                                          <span
                                            className="px-1 rounded text-[9.5px]"
                                            style={{ background: 'var(--retry-soft)', color: 'var(--retry)' }}
                                            title="Pre-emphasis (50/15µs) フラグあり"
                                          >
                                            Pre-Emp
                                          </span>
                                        )}
                                        {tr.fourChannel && (
                                          <span
                                            className="px-1 rounded text-[9.5px]"
                                            style={{ background: 'var(--laser-soft)', color: 'var(--laser)' }}
                                          >
                                            4ch
                                          </span>
                                        )}
                                        {tr.kind === 'audio' && (
                                          <span
                                            className="px-1 rounded text-[9.5px]"
                                            style={{ background: 'var(--deck)', color: 'var(--ink-tertiary)' }}
                                          >
                                            {tr.copyPermitted ? 'SCMS:可' : 'SCMS:保護'}
                                          </span>
                                        )}
                                        {tr.kind === 'data' && (
                                          <span className="text-[10px]" style={{ color: 'var(--retry)' }}>
                                            取込時除外
                                          </span>
                                        )}
                                      </div>
                                    </td>
                                  </tr>
                                ))}
                              </tbody>
                            </table>
                          </div>
                        </div>
                      )}
                    </>
                  );
                })()
              ) : null}
            </div>

            <div className="px-4 py-2.5 border-t flex flex-wrap items-center justify-between gap-2" style={{ borderColor: 'var(--hairline)' }}>
              <button
                className="ds-btn ds-btn-subtle text-xs"
                disabled={discInspectLoading || !selectedDrive}
                onClick={() => openDiscInspector()}
              >
                再検査
              </button>
              <div className="flex items-center gap-2">
                {discInspectData && (
                  <button
                    className="ds-btn ds-btn-subtle text-xs"
                    onClick={() => {
                      const d = discInspectData;
                      const lines = [
                        `[DiscSheet Disc Inspector]`,
                        `Drive: ${d.driveLetter}\\ ${d.driveLabel}`,
                        `Verdict: ${d.discTitle} (${d.discCategory})`,
                        `Media: ${d.mediaProfile} (${d.mediaFamily}) | Status: ${d.discStatus} | Sessions: ${d.sessionCount}`,
                        `Tracks: Audio=${d.audioTrackCount}, Data=${d.dataTrackCount}${d.totalDurationStr ? `, Duration=${d.totalDurationStr}` : ''}`,
                        d.volumeLabel || d.fileSystem ? `Volume: ${d.volumeLabel || '-'} (${d.fileSystem || '-'})` : '',
                        d.atipManufacturer ? `ATIP: ${d.atipManufacturer} (${d.atipLeadIn || '-'} / ${d.atipDiscType || '-'})` : '',
                        d.mcnUpc ? `MCN/UPC: ${d.mcnUpc}` : '',
                        d.hasCdText ? `CD-TEXT: ${[d.cdTextTitle, d.cdTextPerformer].filter(Boolean).join(' / ') || 'Present'}` : '',
                        d.cddbDiscId ? `CDDB: ${d.cddbDiscId} | MB: ${d.mbDiscId || '-'}` : '',
                        d.detectedFeatures.length > 0 ? `Features: ${d.detectedFeatures.join(' / ')}` : '',
                        d.tracks.length > 0
                          ? '\nTracks:\n' +
                            d.tracks
                              .map(
                                (t) =>
                                  `  Tr${String(t.trackNumber).padStart(2, '0')} [S${t.session}] ${t.kind.toUpperCase()} MSF=${t.startMsf} LBA=${t.startLba}..${t.endLba} (${t.durationStr}, ${t.sizeMb.toFixed(1)}MB)${t.preEmphasis ? ' [Pre-Emphasis]' : ''}`
                              )
                              .join('\n')
                          : '',
                      ].filter(Boolean);
                      navigator.clipboard?.writeText(lines.join('\n'));
                      showToast('ディスク素性レポートをコピーしました', 'accurate');
                    }}
                  >
                    レポートをコピー
                  </button>
                )}
                <button className="ds-btn ds-btn-primary h-8 text-xs" onClick={() => setDiscInspectorOpen(false)}>
                  閉じる
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* SOFTWARE VERSION & AUTO-UPDATE MODAL */}
      {updateModalOpen && (
        <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
          <div className="w-full max-w-lg rounded-lg border overflow-hidden" style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}>
            <div className="h-11 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <div className="flex items-center gap-2">
                <img src="/icon.png" alt="DiscSheet" className="w-5 h-5 rounded-[4px]" />
                <span className="text-[13px] font-semibold">DiscSheet バージョン情報・アップデート</span>
              </div>
              <button className="ds-btn px-2" disabled={updateInstalling} onClick={() => setUpdateModalOpen(false)}>✕</button>
            </div>
            <div className="p-4 space-y-3 text-[12.5px]">
              <div
                className="p-3 rounded-md border flex items-center justify-between gap-3"
                style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <img src="/icon.png" alt="DiscSheet" className="w-10 h-10 rounded-[8px] shrink-0" />
                  <div className="min-w-0">
                    <div className="font-semibold text-[14px]">
                      DiscSheet <span className="ds-mono text-[13px]" style={{ color: 'var(--laser)' }}>v{appVersion}</span>
                    </div>
                    <div className="text-[11px]" style={{ color: 'var(--ink-tertiary)' }}>
                      FLAC 1.5.0 CD Ripper &amp; Excel-like Tag Workbench
                    </div>
                  </div>
                </div>
                <button
                  className="ds-btn ds-btn-subtle text-xs shrink-0 gap-1"
                  disabled={updateChecking || updateInstalling}
                  onClick={() => runUpdateCheck(false)}
                >
                  {updateChecking && <span className="ds-spinner" />}
                  <span>{updateChecking ? '確認中...' : '再確認'}</span>
                </button>
              </div>

              {updateChecking ? (
                <div className="py-6 flex items-center justify-center gap-2 text-xs" style={{ color: 'var(--laser)' }}>
                  <span className="ds-spinner" />
                  <span>GitHub Releases の最新バージョンを確認しています...</span>
                </div>
              ) : updateInfo?.hasUpdate ? (
                <div className="space-y-2.5">
                  <div
                    className="p-2.5 rounded-md border flex items-center justify-between gap-2"
                    style={{ background: 'var(--accurate-soft)', borderColor: 'var(--accurate)' }}
                  >
                    <div className="font-semibold ds-mono text-[12.5px]" style={{ color: 'var(--accurate)' }}>
                      v{updateInfo.currentVersion} → v{updateInfo.latestVersion}
                    </div>
                    {updateInfo.assetName && (
                      <span className="text-[11px] ds-mono truncate" style={{ color: 'var(--ink-secondary)' }}>
                        {updateInfo.assetName}
                        {updateInfo.assetSize > 0 ? ` (${(updateInfo.assetSize / (1024 * 1024)).toFixed(1)} MB)` : ''}
                      </span>
                    )}
                  </div>

                  {updateInfo.releaseNotes && (
                    <div className="space-y-1">
                      <div className="text-[11px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>リリースノート</div>
                      <pre
                        className="p-3 rounded border text-[11.5px] ds-mono overflow-auto max-h-48 whitespace-pre-wrap leading-relaxed m-0"
                        style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)', color: 'var(--ink-secondary)' }}
                      >
                        {updateInfo.releaseNotes}
                      </pre>
                    </div>
                  )}

                  {updateInstalling && updateProgress && (
                    <div className="p-2.5 rounded border space-y-1.5" style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}>
                      <div className="flex items-center justify-between text-[11.5px] ds-mono">
                        <span style={{ color: 'var(--laser)' }}>
                          {updateProgress.stage === 'launching'
                            ? 'インストーラを起動してアプリを終了しています...'
                            : 'インストーラをダウンロード中...'}
                        </span>
                        <span>
                          {updateProgress.percent}%
                          {updateProgress.total > 0
                            ? ` (${(updateProgress.downloaded / (1024 * 1024)).toFixed(1)} / ${(updateProgress.total / (1024 * 1024)).toFixed(1)} MB)`
                            : ''}
                        </span>
                      </div>
                      <div className="ds-progress-track w-full h-2">
                        <div
                          className="ds-progress-fill h-full"
                          style={{ width: `${updateProgress.percent}%`, background: 'var(--accurate)' }}
                        />
                      </div>
                    </div>
                  )}
                </div>
              ) : updateInfo?.authRequired ? (
                <div
                  className="p-3 rounded-md border space-y-2 text-[12px]"
                  style={{ background: 'var(--retry-soft)', borderColor: 'var(--hairline)' }}
                >
                  <div className="font-semibold" style={{ color: 'var(--retry)' }}>
                    {updateInfo.message}
                  </div>
                  <p className="text-[11.5px] leading-relaxed m-0" style={{ color: 'var(--ink-secondary)' }}>
                    現在のリポジトリ ({updaterConfig.repo}) は Private のため、アプリ内から最新版を自動取得するには「設定」で読取専用の GitHub トークン (Contents: Read) を登録するか、リポジトリを Public に設定してください。
                  </p>
                  <div className="flex items-center gap-2 pt-1">
                    <button
                      className="ds-btn ds-btn-subtle text-xs"
                      onClick={() => {
                        setUpdateModalOpen(false);
                        setSettingsOpen(true);
                      }}
                    >
                      設定でトークンを登録する
                    </button>
                  </div>
                </div>
              ) : (
                <div
                  className="p-3 rounded-md border text-[12px] flex items-center gap-2"
                  style={{ background: 'var(--accurate-soft)', borderColor: 'var(--hairline)', color: 'var(--accurate)' }}
                >
                  <span>✓</span>
                  <span>{updateInfo?.message || `最新バージョン (v${appVersion}) を使用中です`}</span>
                </div>
              )}
            </div>

            <div className="px-4 py-2.5 border-t flex items-center justify-between gap-2" style={{ borderColor: 'var(--hairline)' }}>
              <button
                className="ds-btn ds-btn-subtle text-xs"
                onClick={() => openExternalUrl(updateInfo?.releaseUrl || `https://github.com/${updaterConfig.repo}/releases`)}
              >
                GitHubでリリースを見る ↗
              </button>
              <div className="flex items-center gap-2">
                <button className="ds-btn ds-btn-subtle text-xs" disabled={updateInstalling} onClick={() => setUpdateModalOpen(false)}>
                  閉じる
                </button>
                {updateInfo?.hasUpdate && updateInfo.downloadUrl && (
                  <button
                    className="ds-btn ds-btn-primary h-8 text-xs px-3 gap-1.5"
                    disabled={updateInstalling}
                    onClick={handleStartUpdateInstall}
                  >
                    {updateInstalling && <span className="ds-spinner" />}
                    <span>{updateInstalling ? 'アップデート中...' : '今すぐ自動アップデート'}</span>
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* STE TAG -> FOLDER HIERARCHY ORGANIZE MODAL */}
      {organizeModalOpen && (
        <div className="fixed inset-0 z-40 flex items-center justify-center p-4" style={{ background: 'rgba(0,0,0,0.56)' }}>
          <div className="w-full max-w-2xl rounded-lg border overflow-hidden" style={{ background: 'var(--deck)', borderColor: 'var(--hairline-strong)', boxShadow: 'var(--panel-shadow)' }}>
            <div className="h-11 flex items-center justify-between px-4 border-b" style={{ borderColor: 'var(--hairline)' }}>
              <span className="text-[13px] font-semibold">タグ → フォルダ階層 一括整理（移動プレビュー）</span>
              <button className="ds-btn px-2" disabled={organizing} onClick={() => setOrganizeModalOpen(false)}>✕</button>
            </div>
            <div className="p-4 space-y-3 text-[12px]">
              <div className="space-y-1.5">
                <label className="block text-[11px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>
                  整理先ベースフォルダ
                </label>
                <div className="flex gap-1.5">
                  <input
                    className="ds-input ds-mono flex-1"
                    value={organizeBaseDir}
                    onChange={(e) => setOrganizeBaseDir(e.target.value)}
                  />
                  <button
                    className="ds-btn ds-btn-subtle text-xs"
                    onClick={async () => {
                      const d = await pickFolderDialog('整理先ベースフォルダを選択');
                      if (d) setOrganizeBaseDir(d);
                    }}
                  >
                    参照
                  </button>
                </div>
              </div>

              <div className="space-y-1.5">
                <label className="block text-[11px] font-medium" style={{ color: 'var(--ink-tertiary)' }}>
                  フォルダ・ファイル命名規則（%ALBUMARTIST% / %ALBUM% / %YEAR% / %DISC% / %TRACK% / %TITLE%）
                </label>
                <input
                  className="ds-input ds-mono"
                  value={organizePattern}
                  onChange={(e) => setOrganizePattern(e.target.value)}
                />
              </div>

              <div className="flex flex-wrap gap-4 text-[11.5px]">
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={organizeMoveSidecars}
                    onChange={(e) => setOrganizeMoveSidecars(e.target.checked)}
                    className="accent-[var(--laser)]"
                  />
                  <span>folder.jpg / .cue / .log も一緒に移動</span>
                </label>
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={organizeRemoveEmpty}
                    onChange={(e) => setOrganizeRemoveEmpty(e.target.checked)}
                    className="accent-[var(--laser)]"
                  />
                  <span>空になった元フォルダを自動削除</span>
                </label>
              </div>

              <div className="space-y-1">
                <div className="flex items-center justify-between text-[11px]" style={{ color: 'var(--ink-tertiary)' }}>
                  <span>移動プレビュー</span>
                  <span className="ds-mono" style={{ color: 'var(--laser)' }}>
                    移動対象: {organizePlanPreview.filter((p) => p.changed).length} / {organizePlanPreview.length} ファイル
                  </span>
                </div>
                <div
                  className="rounded border p-2.5 max-h-60 overflow-y-auto ds-mono text-[11px] space-y-1.5"
                  style={{ background: 'var(--tray-inset)', borderColor: 'var(--hairline)' }}
                >
                  {organizePlanPreview.slice(0, 50).map((item) => (
                    <div key={item.id} className="space-y-0.5 pb-1.5 border-b last:border-b-0 last:pb-0" style={{ borderColor: 'var(--hairline)' }}>
                      <div className="truncate" style={{ color: 'var(--ink-tertiary)' }} title={item.originalPath}>
                        元: {item.originalPath}
                      </div>
                      <div
                        className="truncate"
                        style={{ color: item.changed ? 'var(--accurate)' : 'var(--ink-muted)' }}
                        title={item.targetPath}
                      >
                        {item.changed ? `先: ${item.targetPath}` : '（変更なし）'}
                      </div>
                    </div>
                  ))}
                  {organizePlanPreview.length > 50 && (
                    <div className="text-[10.5px] text-center" style={{ color: 'var(--ink-tertiary)' }}>
                      …他 {organizePlanPreview.length - 50} ファイル
                    </div>
                  )}
                </div>
              </div>
            </div>
            <div className="px-4 py-2.5 border-t flex justify-end gap-2" style={{ borderColor: 'var(--hairline)' }}>
              <button className="ds-btn ds-btn-subtle text-xs" disabled={organizing} onClick={() => setOrganizeModalOpen(false)}>
                キャンセル
              </button>
              <button
                className="ds-btn ds-btn-primary h-8 text-xs px-3 gap-1.5"
                disabled={organizing || organizePlanPreview.filter((p) => p.changed).length === 0}
                onClick={handleRunOrganize}
              >
                {organizing && <span className="ds-spinner" />}
                <span>{organizing ? '整理中...' : `一括移動を実行 (${organizePlanPreview.filter((p) => p.changed).length}件)`}</span>
              </button>
            </div>
          </div>
        </div>
      )}

      {/* FULL-WINDOW DRAG & DROP OVERLAY */}
      {dragOverWindow && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center pointer-events-none"
          style={{ background: 'rgba(10, 14, 20, 0.72)', backdropFilter: 'blur(4px)' }}
        >
          <div
            className="px-8 py-6 rounded-xl border-2 border-dashed text-center space-y-1.5"
            style={{ background: 'var(--deck)', borderColor: 'var(--laser)', boxShadow: 'var(--panel-shadow)' }}
          >
            <div className="text-[16px] font-semibold" style={{ color: 'var(--laser)' }}>
              フォルダ・音楽ファイルをドロップして読み込み
            </div>
            <div className="text-[12px]" style={{ color: 'var(--ink-secondary)' }}>
              FLAC / MP3 / M4A / WAV / Opus 等を自動で「フォルダタグ編集」モードで開きます
            </div>
          </div>
        </div>
      )}

      {/* TOAST */}
      {toast.visible && (
        <div
          className="fixed bottom-[78px] right-4 z-50 px-3.5 py-2 rounded-md border text-xs font-medium flex items-center gap-2"
          style={{ background: 'var(--deck-elevated)', borderColor: 'var(--hairline-strong)', color: 'var(--ink-primary)', boxShadow: 'var(--panel-shadow)' }}
        >
          <span
            className="w-1.5 h-1.5 rounded-full"
            style={{
              background:
                toast.tone === 'accurate' ? 'var(--accurate)' : toast.tone === 'retry' ? 'var(--retry)' : toast.tone === 'fault' ? 'var(--fault)' : 'var(--laser)',
            }}
          />
          <span>{toast.msg}</span>
        </div>
      )}
    </div>
  );
}
