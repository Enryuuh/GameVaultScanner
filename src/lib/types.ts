// Espejo de src-tauri/src/types.rs

export type Platform =
  | 'steam' | 'epic' | 'gog' | 'xbox' | 'battlenet' | 'ubisoft' | 'ea' | 'emulator' | 'other'

export type ItemKind = 'game' | 'folder' | 'file'

export interface Workshop {
  path: string
  sizeBytes: number
}

export interface DetectedGame {
  name: string
  path: string
  /** Todo lo que ocupa, con el Workshop incluido. */
  sizeBytes: number
  platform: Platform
  drive: string
  kind: ItemKind
  appId?: string
  lastPlayed?: number
  /** Vertical, para listas. */
  cover?: string
  /** Panoramica, sin titulo. */
  hero?: string
  workshop?: Workshop
}

/** Algo que ocupa espacio y quiza sobre: restos de un juego desinstalado, una cache o la papelera. */
export interface CleanupItem {
  kind: 'leftover' | 'cache' | 'trash'
  name: string
  path: string
  drive: string
  sizeBytes: number
  /** Que es y que pasa si se borra. Vacio en los restos. */
  note: string
  /** La tienda que lo dejo. Solo en los restos. */
  platform?: Platform
}

/** Una parte de lo que ocupa un disco sin ser un juego. */
export interface OtherItem {
  name: string
  /** Vacia si no hay una sola carpeta que abrir. */
  path: string
  sizeBytes: number
  note: string
}

export interface Change {
  /** `other` es lo que no son juegos, por disco. */
  kind: 'new' | 'removed' | 'grown' | 'shrunk' | 'other'
  name: string
  path: string
  drive: string
  platform?: Platform
  /** Negativo si ahora ocupa menos. */
  bytes: number
}

export interface Changes {
  /** Fecha de la busqueda con la que se compara. */
  since: number
  until: number
  items: Change[]
}

export interface Move {
  path: string
  /** `null` si estaria mejor en un SSD pero no cabe en ninguno. */
  to: string | null
  /** `any`: sus requisitos no piden SSD. */
  need: 'ssd' | 'recommended' | 'any' | 'unknown'
}

export interface MoveReport {
  moves: Move[]
  /** Juegos de los que no se sabe si necesitan SSD. */
  unknown: string[]
  error?: string
}

export interface DiskInfo {
  drive: string
  label: string
  totalBytes: number
  usedBytes: number
  freeBytes: number
  driveType: 'fixed' | 'removable' | 'network' | 'virtual' | 'other'
  /** Falta si no se puede saber. */
  media?: 'ssd' | 'hdd'
}

export interface ScanProgress {
  phase: string
  /** Entre 0 y 1. */
  fraction: number
  detail?: string
  level: 'info' | 'error'
}

export interface ScanOptions {
  platformToggles: Partial<Record<Platform, boolean>>
  scanPaths: string[]
  includeHeavyFolders: boolean
  heavyMinBytes: number
}

export type Theme = 'system' | 'light' | 'dark'

export interface AppSettings extends ScanOptions {
  theme: Theme
  /** Permiso para consultar en la tienda de Steam que juegos piden SSD. */
  checkRequirements: boolean
}

export interface LoadedSettings {
  settings: AppSettings
  /** Solo si el archivo estaba dañado: de donde salieron estos. */
  recovered?: 'backup' | 'defaults'
}

export interface CsvFormat {
  separator: string
  decimal: string
}

export interface ScanError {
  source: string
  message: string
}

export interface ScanResults {
  games: DetectedGame[]
  heavyItems: DetectedGame[]
  /** Del ultimo analisis completo, que puede ser anterior a esta busqueda. */
  heavyScannedAt?: number
  disks: DiskInfo[]
  scannedAt: number
  durationMs: number
  errors: ScanError[]
}

export interface UninstallResult {
  ok: boolean
  message: string
}
