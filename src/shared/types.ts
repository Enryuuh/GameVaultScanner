export type Platform =
  | 'steam'
  | 'epic'
  | 'gog'
  | 'xbox'
  | 'battlenet'
  | 'ubisoft'
  | 'ea'
  | 'emulator'
  | 'other'

/** Que representa una fila: un juego detectado, o una carpeta/archivo pesado del disco. */
export type ItemKind = 'game' | 'folder' | 'file'

export interface DetectedGame {
  name: string
  path: string
  sizeBytes: number
  platform: Platform
  drive: string
  appId?: string
  lastPlayed?: number
  /** Ausente equivale a 'game' (todos los scanners de plataforma). */
  kind?: ItemKind
}

export type DriveType = 'fixed' | 'removable' | 'network' | 'optical' | 'other'

export interface DiskInfo {
  drive: string
  label: string
  totalBytes: number
  usedBytes: number
  freeBytes: number
  gamesBytes: number
  gameCount: number
  driveType: DriveType
}

export interface ScanProgress {
  phase: string
  current: number
  total: number
  detail?: string
  level?: 'info' | 'error'
}

/** Lo que el renderer manda al iniciar un escaneo. El main no lee settings.json por su cuenta. */
export interface ScanOptions {
  platformToggles: Record<Platform, boolean>
  scanPaths: string[]
  includeHeavyFolders: boolean
  heavyMinBytes: number
}

export interface ScanError {
  source: string
  message: string
}

/** Subir esto invalida los cache.json existentes en vez de leerlos a medias. */
export const SCAN_RESULTS_VERSION = 2

export interface ScanResults {
  version: number
  games: DetectedGame[]
  /** Carpetas/archivos pesados que no son juegos. Vacio salvo que se active en Settings. */
  heavyItems: DetectedGame[]
  disks: DiskInfo[]
  scannedAt: number
  errors: ScanError[]
  cancelled: boolean
}

export type UninstallAction =
  | 'steam'
  | 'appx'
  | 'launcher'
  | 'registry-uninstaller'
  | 'open-folder'
  | 'unsupported'

export interface UninstallResult {
  ok: boolean
  action: UninstallAction
  message: string
}

export interface AppSettings {
  scanPaths: string[]
  platformToggles: Record<string, boolean>
  /** Escaneo de todo lo que pesa en los discos, no solo juegos. Apagado por defecto. */
  includeHeavyFolders: boolean
  heavyMinBytes: number
}

/** Superficie que el preload expone en window.api. */
export interface ElectronAPI {
  startScan: (options: ScanOptions) => Promise<ScanResults | null>
  cancelScan: () => Promise<void>
  pauseScan: () => Promise<void>
  resumeScan: () => Promise<void>
  getDiskInfo: () => Promise<DiskInfo[]>
  loadCache: () => Promise<ScanResults | null>
  onScanProgress: (callback: (progress: ScanProgress) => void) => () => void
  minimizeWindow: () => void
  maximizeWindow: () => void
  closeWindow: () => void
  loadSettings: () => Promise<AppSettings | null>
  saveSettings: (settings: AppSettings) => Promise<void>
  clearCache: () => Promise<boolean>
  openPath: (path: string) => Promise<void>
  selectFolder: () => Promise<string | null>
  uninstallGame: (game: DetectedGame) => Promise<UninstallResult>
}
