export interface DriveInfo {
  letter: string;
  label: string;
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
  tracks: CdTrackToc[];
}

export interface MetadataTrack {
  num: string;
  title: string;
  artist: string;
  composer: string;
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
  duration: string;
  coverDataUrl: string | null;
  coverInfo: string | null;
  checked?: boolean;
  justSaved?: boolean;
  lockedError?: string;
  coverChanged?: boolean;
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
  duration: string;
  checked: boolean;
  status: 'ready' | 'reading' | 'retry' | 'encoding' | 'done' | 'error';
  progress: number;
  speed: string;
  ratio: string;
  arText: string;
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
}

export interface RipProgressEvent {
  trackNumber: number;
  status: 'reading' | 'retry' | 'encoding' | 'done' | 'error';
  progress: number;
  speed: string;
  ratio: string;
  arText: string;
  error?: string | null;
}

export interface RipCompleteResult {
  outputDir: string;
  logText: string;
  cuePath: string | null;
  completedTracks: number;
  ejected: boolean;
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
  coverDataUrl: string | null;
  coverChanged: boolean;
}

export interface SteSaveResult {
  id: string;
  ok: boolean;
  newPath: string;
  error: string | null;
}
