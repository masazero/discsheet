export interface DriveInfo {
  letter: string;
  label: string;
  vendor?: string;
  product?: string;
  firmware?: string;
  serialNumber?: string;
  busType?: string;
  loadingMechanism?: string;
  bufferKb?: number;
  maxReadSpeedKbps?: number;
  maxReadSpeedX?: number;
  currentReadSpeedX?: number;
  cddaSupported?: boolean | null;
  accurateStream?: boolean | null;
  c2Pointers?: boolean | null;
  rwSubchannel?: boolean | null;
  isrcSupported?: boolean | null;
  upcSupported?: boolean | null;
  multiSessionSupported?: boolean | null;
  cdTextSupported?: boolean | null;
  fullTocSupported?: boolean | null;
  currentMedia?: string;
  supportedMedia?: string[];
  hasAudioCd: boolean;
  trackCount: number;
  readOffset: number;
  offsetVerified: boolean;
}

export interface CdTrackToc {
  trackNumber: number;
  startLba: number;
  lengthSectors: number;
  durationSec: number;
  durationStr: string;
  isAudio: boolean;
}

export interface CdTocInfo {
  driveLetter: string;
  driveLabel: string;
  readOffset: number;
  offsetVerified: boolean;
  cddbDiscId: string;
  mbDiscId: string;
  arId1: number;
  arId2: number;
  totalDurationSec: number;
  leadoutLba: number;
  isMultisession?: boolean;
  sessionCount?: number;
  dataTrackCount?: number;
  discTypeLabel?: string;
  tracks: CdTrackToc[];
}

export interface MetadataTrack {
  num: string;
  title: string;
  artist: string;
  composer: string;
  lyricist?: string;
  arranger?: string;
  comment?: string;
  publisher?: string;
  titleSort: string;
  duration: string;
}

export interface MetadataCandidate {
  source: string;
  sourceLabel: string;
  confidence: number;
  releaseId: string;
  releaseGroupId?: string | null;
  album: string;
  albumArtist: string;
  artistSort: string;
  albumSort: string;
  year: string;
  genre: string;
  disc: string;
  catalog: string;
  publisher?: string;
  comment?: string;
  coverUrl: string | null;
  tracks: MetadataTrack[];
}

export interface AutoCoverResult {
  dataUrl: string;
  width: number;
  height: number;
  source: string;
}

export interface CoverCandidate {
  source: string;
  label: string;
  url: string;
  fallbackUrl?: string | null;
  width: number;
  height: number;
  dataUrl: string | null;
}

export interface ResizedImageResult {
  dataUrl: string;
  width: number;
  height: number;
  originalWidth: number;
  originalHeight: number;
  bytes: number;
}

export interface EncoderPreset {
  id: string;
  name: string;
  shortName: string;
  extension: string;
  executable: string;
  args: string[];
  lossless: boolean;
  builtin: boolean;
  description: string;
  available: boolean;
  resolvedPath: string | null;
}

export interface SteTrack {
  id: string;
  filePath: string;
  folder: string;
  filename: string;
  spec: string;
  tagFormat: string;
  album: string;
  albumArtist: string;
  artistSort: string;
  albumSort: string;
  year: string;
  genre: string;
  disc: string;
  catalog: string;
  num: string;
  title: string;
  artist: string;
  composer: string;
  titleSort: string;
  comment: string;
  publisher: string;
  bpm: string;
  lyricist: string;
  arranger: string;
  grouping: string;
  lyrics: string;
  duration: string;
  coverDataUrl: string | null;
  coverInfo: string | null;
  checked?: boolean;
  justSaved?: boolean;
  lockedError?: string;
  coverChanged?: boolean;
  verifyStatus?: 'ok' | 'fail' | 'unsupported';
  verifyDetail?: string;
}

export interface CdTrackRow {
  id: string;
  trackNumber: number;
  startLba: number;
  lengthSectors: number;
  num: string;
  title: string;
  artist: string;
  composer: string;
  titleSort: string;
  comment: string;
  publisher: string;
  bpm: string;
  lyricist: string;
  arranger: string;
  grouping: string;
  lyrics: string;
  duration: string;
  checked: boolean;
  status: 'ready' | 'existing' | 'reading' | 'retry' | 'encoding' | 'done' | 'skipped' | 'error';
  progress: number;
  speed: string;
  ratio: string;
  arStatus: '' | 'accurate' | 'unregistered' | 'mismatch' | 'disabled';
  arText: string;
  verifyStatus: '' | 'ok' | 'fail' | 'na';
  verifyText: string;
  outputPath?: string;
  error?: string;
}

export interface AlbumMeta {
  album: string;
  albumArtist: string;
  artistSort: string;
  albumSort: string;
  year: string;
  genre: string;
  disc: string;
  catalog: string;
  releaseId?: string;
  releaseGroupId?: string;
}

export interface RipProgressEvent {
  trackNumber: number;
  status: 'reading' | 'retry' | 'encoding' | 'done' | 'skipped' | 'error';
  progress: number;
  speed: string;
  ratio: string;
  arStatus: '' | 'accurate' | 'unregistered' | 'mismatch' | 'disabled';
  arText: string;
  verifyStatus: '' | 'ok' | 'fail' | 'na';
  verifyText: string;
  outputPath?: string | null;
  error?: string | null;
}

export interface OffsetCalibrationResult {
  driveLabel: string;
  detectedOffset: number;
  currentOffset: number;
  matchedTracks: number;
  checkedTracks: number;
  confidence: number;
  message: string;
}

export interface RipHistoryTrack {
  trackNumber: number;
  num: string;
  title: string;
  artist: string;
  arStatus: string;
  arText: string;
  verifyStatus: string;
  verifyText: string;
  ratio: string;
  outputPath?: string | null;
}

export interface RipHistoryEntry {
  id: string;
  timestamp: string;
  album: string;
  albumArtist: string;
  disc: string;
  cddbDiscId: string;
  driveLabel: string;
  readOffset: number;
  codecName: string;
  outputDir: string;
  cuePath?: string | null;
  completedTracks: number;
  skippedTracks: number;
  accurateCount: number;
  mismatchCount: number;
  unregisteredCount: number;
  verifyOkCount: number;
  replayGainApplied: boolean;
  tracks: RipHistoryTrack[];
  logText: string;
}

export interface RipCompleteResult {
  outputDir: string;
  logText: string;
  cuePath: string | null;
  completedTracks: number;
  skippedTracks: number;
  ejected: boolean;
  replayGainApplied?: boolean;
  historyEntry?: RipHistoryEntry | null;
}

export interface ExistingFileCheckTrack {
  trackNumber: number;
  num: string;
  title: string;
  artist: string;
}

export interface ExistingFileCheckRequest {
  outputBaseDir: string;
  pathPattern: string;
  extension: string;
  album: string;
  albumArtist: string;
  year: string;
  disc?: string;
  multiDiscMode?: string;
  tracks: ExistingFileCheckTrack[];
}

export interface ExistingFileCheckResult {
  trackNumber: number;
  exists: boolean;
  filePath: string;
}

export interface AudioVerifyResult {
  id: string;
  filePath: string;
  status: 'ok' | 'fail' | 'unsupported';
  detail: string;
}

export interface CdPreviewResult {
  wavPath: string;
  durationSec: number;
  isPartial: boolean;
}

export interface SteSaveItem {
  id: string;
  originalPath: string;
  newFilename: string;
  album: string;
  albumArtist: string;
  artistSort: string;
  albumSort: string;
  year: string;
  genre: string;
  disc: string;
  catalog: string;
  num: string;
  title: string;
  artist: string;
  composer: string;
  titleSort: string;
  comment: string;
  publisher: string;
  bpm: string;
  lyricist: string;
  arranger: string;
  grouping: string;
  lyrics: string;
  id3Version?: string;
  coverDataUrl: string | null;
  coverChanged: boolean;
}

export interface SteSaveResult {
  id: string;
  ok: boolean;
  newPath: string;
  tagFormat: string | null;
  error: string | null;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  authRequired: boolean;
  releaseUrl: string;
  releaseNotes: string;
  publishedAt: string;
  assetName: string | null;
  assetApiUrl: string | null;
  downloadUrl: string | null;
  assetSize: number;
  message: string;
}

export interface UpdateInstallRequest {
  assetName: string;
  assetApiUrl: string | null;
  downloadUrl: string;
}

export interface UpdateProgressEvent {
  downloaded: number;
  total: number;
  percent: number;
  stage: 'downloading' | 'launching';
}

export interface UpdaterConfigStatus {
  hasToken: boolean;
  repo: string;
}

export interface SortReadingItem {
  id: string;
  text: string;
  kind: 'artist' | 'album' | 'title';
}

export interface SortReadingRequest {
  items: SortReadingItem[];
  script: 'hiragana' | 'katakana';
  useWikipedia: boolean;
}

export interface SortReadingResult {
  id: string;
  reading: string;
  source: 'wikipedia' | 'msime' | 'rule';
}

export interface DriveMediaState {
  hasAudioCd: boolean;
  trackCount: number;
  cddbDiscId: string;
  mediaPresent?: boolean;
  mediaProfile?: string;
  discCategory?: string;
  discLabel?: string;
  volumeLabel?: string;
  mediaKey?: string;
}

export interface DiscTrackEntry {
  trackNumber: number;
  session: number;
  kind: 'audio' | 'data';
  startLba: number;
  endLba: number;
  lengthSectors: number;
  startMsf: string;
  durationStr: string;
  sizeMb: number;
  preEmphasis: boolean;
  copyPermitted: boolean;
  fourChannel: boolean;
}

export interface DiscInspectionResult {
  driveLetter: string;
  driveLabel: string;
  mediaPresent: boolean;
  isAudioRippable: boolean;
  mediaProfile: string;
  mediaFamily: string;
  discCategory: string;
  discTitle: string;
  discExplanation: string;
  discStatus: string;
  erasable: boolean | null;
  sessionCount: number;
  audioTrackCount: number;
  dataTrackCount: number;
  totalDurationStr: string;
  totalCapacityBytes: number;
  usedBytes: number;
  mcnUpc: string | null;
  hasCdText: boolean;
  cdTextTitle: string | null;
  cdTextPerformer: string | null;
  cddbDiscId: string | null;
  mbDiscId: string | null;
  arId1: number | null;
  arId2: number | null;
  atipManufacturer: string | null;
  atipLeadIn: string | null;
  atipDiscType: string | null;
  volumeLabel: string | null;
  fileSystem: string | null;
  detectedFeatures: string[];
  rootEntries: string[];
  tracks: DiscTrackEntry[];
}

export interface LyricsQueryItem {
  id: string;
  title: string;
  artist: string;
  album: string;
  durationSec: number;
}

export interface LyricsFetchRequest {
  items: LyricsQueryItem[];
  preferSynced: boolean;
}

export interface LyricsFetchResult {
  id: string;
  lyrics: string | null;
  synced: boolean;
}

export interface OrganizePlanItem {
  id: string;
  originalPath: string;
  targetPath: string;
}

export interface OrganizeFilesRequest {
  items: OrganizePlanItem[];
  moveSidecars: boolean;
  removeEmptyDirs: boolean;
}

export interface OrganizeFileResult {
  id: string;
  ok: boolean;
  originalPath: string;
  newPath: string;
  error: string | null;
}

export interface OrganizeFilesResponse {
  results: OrganizeFileResult[];
  movedCount: number;
  skippedCount: number;
  sidecarsMoved: number;
  removedDirs: number;
}
