import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type {
  AppSettings, Changes, CleanupItem, CsvFormat, DetectedGame, DiskInfo, LoadedSettings, MoveReport, OtherItem,
  ScanOptions, ScanProgress, ScanResults, UninstallResult
} from './types'

/** Todo lo que la interfaz puede pedirle al motor en Rust. */
export const api = {
  /** Devuelve `null` si se detuvo. */
  startScan(options: ScanOptions, onProgress: (p: ScanProgress) => void): Promise<ScanResults | null> {
    const channel = new Channel<ScanProgress>()
    channel.onmessage = onProgress
    return invoke('start_scan', { options, onProgress: channel })
  },
  cancelScan: () => invoke<void>('cancel_scan'),
  pauseScan: () => invoke<void>('pause_scan'),
  resumeScan: () => invoke<void>('resume_scan'),
  getDisks: () => invoke<DiskInfo[]>('get_disks'),
  loadResults: () => invoke<ScanResults | null>('load_results'),
  findCleanup: () => invoke<CleanupItem[]>('find_cleanup'),
  /** Recorre el disco entero: tarda. */
  otherFiles: (drive: string) => invoke<OtherItem[]>('other_files', { drive }),
  /** `null` si aun no hay dos busquedas que comparar. */
  findChanges: () => invoke<Changes | null>('find_changes'),
  /** Sin el permiso de Ajustes llega vacio. */
  findMoves: () => invoke<MoveReport>('find_moves'),
  clearResults: () => invoke<void>('clear_results'),
  loadSettings: () => invoke<LoadedSettings>('load_settings'),
  saveSettings: (settings: AppSettings) => invoke<void>('save_settings', { settings }),
  openPath: (path: string) => invoke<void>('open_path', { path }),
  uninstallGame: (game: DetectedGame) => invoke<UninstallResult>('uninstall_game', { game }),
  selectFolder: () => invoke<string | null>('select_folder'),
  exportFile: (name: string, content: string) =>
    invoke<string | null>('export_file', { name, content }),
  csvFormat: () => invoke<CsvFormat>('csv_format'),
  imageUrl: (path: string) => convertFileSrc(path),
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close()
}
