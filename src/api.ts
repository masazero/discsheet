import { invoke, convertFileSrc } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import { openPath } from '@tauri-apps/plugin-opener';
import type {
  AudioVerifyResult,
  AutoCoverResult,
  CdPreviewResult,
  CdTocInfo,
  CoverCandidate,
  DiscInspectionResult,
  DriveInfo,
  DriveMediaState,
  EncoderPreset,
  ExistingFileCheckRequest,
  ExistingFileCheckResult,
  LyricsFetchRequest,
  LyricsFetchResult,
  MetadataCandidate,
  OffsetCalibrationResult,
  OrganizeFilesRequest,
  OrganizeFilesResponse,
  ResizedImageResult,
  RipCompleteResult,
  RipHistoryEntry,
  RipProgressEvent,
  SortReadingRequest,
  SortReadingResult,
  SteSaveItem,
  SteSaveResult,
  SteTrack,
  UpdateCheckResult,
  UpdateInstallRequest,
  UpdateProgressEvent,
  UpdaterConfigStatus,
} from './types';

export const isTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export async function getDefaultMusicDir(): Promise<string> {
  if (!isTauri()) return 'C:\\Users\\Music\\FLAC';
  return invoke<string>('get_default_music_dir');
}

export async function getEncodersDir(): Promise<string> {
  if (!isTauri()) return '%APPDATA%\\DiscSheet\\encoders';
  return invoke<string>('get_encoders_dir');
}

export async function openFolderInExplorer(path: string): Promise<void> {
  if (!isTauri()) return;
  await openPath(path);
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauri()) {
    window.open(url, '_blank', 'noopener,noreferrer');
    return;
  }
  await invoke('open_external_url', { url });
}

export async function pickFolderDialog(title: string): Promise<string | null> {
  if (!isTauri()) return null;
  const selected = await open({ directory: true, multiple: false, title });
  return typeof selected === 'string' ? selected : null;
}

export async function listOpticalDrives(): Promise<DriveInfo[]> {
  if (!isTauri()) return [];
  return invoke<DriveInfo[]>('list_optical_drives');
}

export async function readCdToc(driveLetter: string): Promise<CdTocInfo> {
  return invoke<CdTocInfo>('read_cd_toc', { driveLetter });
}

export async function ejectOpticalDrive(driveLetter: string): Promise<void> {
  if (!isTauri()) return;
  await invoke('eject_optical_drive', { driveLetter });
}

export async function lookupCdMetadata(toc: CdTocInfo): Promise<MetadataCandidate[]> {
  return invoke<MetadataCandidate[]>('lookup_cd_metadata', { toc });
}

export async function searchCdMetadata(query: string): Promise<MetadataCandidate[]> {
  return invoke<MetadataCandidate[]>('search_cd_metadata', { query });
}

export async function searchAlbumCovers(
  album: string,
  artist: string,
  mbReleaseId: string | null,
  mbReleaseGroupId?: string | null
): Promise<CoverCandidate[]> {
  return invoke<CoverCandidate[]>('search_album_covers', {
    album,
    artist,
    mbReleaseId,
    mbReleaseGroupId: mbReleaseGroupId ?? null,
  });
}

export async function searchWebCovers(query: string): Promise<CoverCandidate[]> {
  return invoke<CoverCandidate[]>('search_web_covers', { query });
}

export async function autoFetchCover(params: {
  coverUrl: string | null;
  mbReleaseId: string | null;
  mbReleaseGroupId: string | null;
  album: string;
  artist: string;
  maxDim: number;
}): Promise<AutoCoverResult | null> {
  return invoke<AutoCoverResult | null>('auto_fetch_cover', params);
}

export async function fetchCoverResized(
  url: string,
  maxDim: number,
  fallbackUrl?: string | null
): Promise<ResizedImageResult> {
  return invoke<ResizedImageResult>('fetch_cover_resized', {
    url,
    fallbackUrl: fallbackUrl ?? null,
    maxDim,
  });
}

export async function resizeCoverDataUrl(dataUrl: string, maxDim: number): Promise<ResizedImageResult> {
  return invoke<ResizedImageResult>('resize_cover_data_url', { dataUrl, maxDim });
}

export async function scanMusicFolder(folderPath: string): Promise<SteTrack[]> {
  return invoke<SteTrack[]>('scan_music_folder', { folderPath });
}

export async function saveSteTracks(items: SteSaveItem[], coverMaxDim: number): Promise<SteSaveResult[]> {
  return invoke<SteSaveResult[]>('save_ste_tracks', { items, coverMaxDim });
}

export async function checkExistingRipFiles(
  request: ExistingFileCheckRequest
): Promise<ExistingFileCheckResult[]> {
  if (!isTauri()) return [];
  return invoke<ExistingFileCheckResult[]>('check_existing_rip_files', { request });
}

export async function verifyAudioFiles(
  items: [string, string][]
): Promise<AudioVerifyResult[]> {
  if (!isTauri()) return [];
  return invoke<AudioVerifyResult[]>('verify_audio_files', { items });
}

export async function getCdStreamUrl(params: {
  driveLetter: string;
  startLba: number;
  lengthSectors: number;
}): Promise<string> {
  return invoke<string>('get_cd_stream_url', params);
}

export async function extractCdPreviewWav(params: {
  driveLetter: string;
  trackNumber: number;
  startLba: number;
  lengthSectors: number;
  readOffset: number;
  maxSecs?: number;
}): Promise<CdPreviewResult> {
  return invoke<CdPreviewResult>('extract_cd_preview_wav', params);
}

export async function listEncoders(): Promise<EncoderPreset[]> {
  if (!isTauri()) {
    return [
      {
        id: 'flac',
        name: 'FLAC 1.5 (-8 最高圧縮)',
        shortName: 'FLAC',
        extension: 'flac',
        executable: 'flac.exe',
        args: ['-8', '--verify', '-j', '{threads}'],
        lossless: true,
        builtin: true,
        description: '公式 FLAC 1.5.0 マルチスレッド・デコード自動検証付き',
        available: true,
        resolvedPath: 'encoders\\flac.exe',
      },
    ];
  }
  return invoke<EncoderPreset[]>('list_encoders');
}

export async function startCdRip(request: Record<string, unknown>): Promise<RipCompleteResult> {
  return invoke<RipCompleteResult>('start_cd_rip', { request });
}

export async function cancelCdRip(): Promise<void> {
  if (!isTauri()) return;
  await invoke('cancel_cd_rip');
}

export async function onRipProgress(cb: (ev: RipProgressEvent) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return listen<RipProgressEvent>('rip-progress', (event) => cb(event.payload));
}

export function audioFileToSrc(filePath: string): string {
  if (!isTauri()) return '';
  return convertFileSrc(filePath);
}

export async function getAppVersion(): Promise<string> {
  if (!isTauri()) return '0.7.3';
  return invoke<string>('get_app_version');
}

export async function getUpdaterConfig(): Promise<UpdaterConfigStatus> {
  if (!isTauri()) return { hasToken: false, repo: 'masazero/discsheet' };
  return invoke<UpdaterConfigStatus>('get_updater_config');
}

export async function saveUpdaterToken(token: string | null): Promise<UpdaterConfigStatus> {
  if (!isTauri()) return { hasToken: Boolean(token && token.trim()), repo: 'masazero/discsheet' };
  return invoke<UpdaterConfigStatus>('save_updater_token', { token });
}

export async function checkForUpdates(): Promise<UpdateCheckResult> {
  if (!isTauri()) {
    return {
      currentVersion: '0.7.3',
      latestVersion: '0.7.3',
      hasUpdate: false,
      authRequired: false,
      releaseUrl: 'https://github.com/masazero/discsheet/releases',
      releaseNotes: '',
      publishedAt: '',
      assetName: null,
      assetApiUrl: null,
      downloadUrl: null,
      assetSize: 0,
      message: '最新バージョン (v0.7.3) を使用中です',
    };
  }
  return invoke<UpdateCheckResult>('check_for_updates');
}

export async function downloadAndInstallUpdate(request: UpdateInstallRequest): Promise<void> {
  if (!isTauri()) return;
  await invoke('download_and_install_update', { request });
}

export async function onUpdateProgress(cb: (ev: UpdateProgressEvent) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return listen<UpdateProgressEvent>('update-progress', (event) => cb(event.payload));
}

export async function generateSortReadings(request: SortReadingRequest): Promise<SortReadingResult[]> {
  if (!isTauri()) {
    return request.items.map((it) => ({
      id: it.id,
      reading: it.text.replace(/^(The|A|An)\s+/i, '').trim(),
      source: 'rule',
    }));
  }
  return invoke<SortReadingResult[]>('generate_sort_readings', { request });
}

export async function fetchLyricsBatch(request: LyricsFetchRequest): Promise<LyricsFetchResult[]> {
  if (!isTauri()) return request.items.map((it) => ({ id: it.id, lyrics: null, synced: false }));
  return invoke<LyricsFetchResult[]>('fetch_lyrics_batch', { request });
}

export async function scanDroppedPaths(paths: string[]): Promise<SteTrack[]> {
  if (!isTauri()) return [];
  return invoke<SteTrack[]>('scan_dropped_paths', { paths });
}

export async function organizeFilesByTags(request: OrganizeFilesRequest): Promise<OrganizeFilesResponse> {
  return invoke<OrganizeFilesResponse>('organize_files_by_tags', { request });
}

export async function getStartupOpenPaths(): Promise<string[]> {
  if (!isTauri()) return [];
  return invoke<string[]>('get_startup_open_paths');
}

export async function getExplorerMenuStatus(): Promise<boolean> {
  if (!isTauri()) return false;
  return invoke<boolean>('get_explorer_menu_status');
}

export async function setExplorerMenuEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauri()) return enabled;
  return invoke<boolean>('set_explorer_menu_enabled', { enabled });
}

export async function checkDriveMediaState(driveLetter: string): Promise<DriveMediaState> {
  if (!isTauri()) {
    return {
      hasAudioCd: false,
      trackCount: 0,
      cddbDiscId: '',
      mediaPresent: false,
      mediaProfile: '',
      discCategory: 'empty',
      discLabel: '',
      volumeLabel: '',
      mediaKey: '',
    };
  }
  return invoke<DriveMediaState>('check_drive_media_state', { driveLetter });
}

export async function inspectOpticalDisc(driveLetter: string): Promise<DiscInspectionResult> {
  if (!isTauri()) {
    throw new Error('ディスク素性インスペクタは Windows デスクトップ版で動作します');
  }
  return invoke<DiscInspectionResult>('inspect_optical_disc', { driveLetter });
}

export async function applyReplayGainFlac(paths: string[]): Promise<number> {
  if (!isTauri()) return 0;
  return invoke<number>('apply_replay_gain_flac', { paths });
}

export async function onWindowFileDrop(
  cb: (ev: { type: 'enter' | 'over' | 'drop' | 'leave'; paths?: string[] }) => void
): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return getCurrentWindow().onDragDropEvent((event) => {
    const p = event.payload;
    if (p.type === 'enter') cb({ type: 'enter', paths: p.paths });
    else if (p.type === 'over') cb({ type: 'over' });
    else if (p.type === 'drop') cb({ type: 'drop', paths: p.paths });
    else cb({ type: 'leave' });
  });
}

const LOCAL_SETTINGS_KEY = 'discsheet_settings_v1';

export async function loadAppSettings(): Promise<Record<string, unknown> | null> {
  if (isTauri()) {
    try {
      const disk = await invoke<Record<string, unknown> | null>('load_app_settings');
      if (disk && typeof disk === 'object') {
        try {
          window.localStorage.setItem(LOCAL_SETTINGS_KEY, JSON.stringify(disk));
        } catch {
          // ignore
        }
        return disk;
      }
    } catch {
      // fall through to localStorage
    }
  }
  try {
    const raw = window.localStorage.getItem(LOCAL_SETTINGS_KEY);
    if (raw) return JSON.parse(raw) as Record<string, unknown>;
  } catch {
    // ignore
  }
  return null;
}

export async function saveAppSettings(settingsData: Record<string, unknown>): Promise<void> {
  try {
    window.localStorage.setItem(LOCAL_SETTINGS_KEY, JSON.stringify(settingsData));
  } catch {
    // ignore
  }
  if (isTauri()) {
    try {
      await invoke('save_app_settings', { settingsData });
    } catch {
      // ignore
    }
  }
}

export async function loadRipHistory(): Promise<RipHistoryEntry[]> {
  if (!isTauri()) return [];
  try {
    return await invoke<RipHistoryEntry[]>('load_rip_history');
  } catch {
    return [];
  }
}

export async function deleteRipHistoryEntry(id: string): Promise<RipHistoryEntry[]> {
  if (!isTauri()) return [];
  return invoke<RipHistoryEntry[]>('delete_rip_history_entry', { id });
}

export async function clearRipHistory(): Promise<void> {
  if (!isTauri()) return;
  await invoke('clear_rip_history');
}

export async function calibrateDriveOffset(driveLetter: string): Promise<OffsetCalibrationResult> {
  return invoke<OffsetCalibrationResult>('calibrate_drive_offset', { driveLetter });
}
