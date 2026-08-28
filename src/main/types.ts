import type { Platform, DetectedGame } from '../shared/types'

export type {
  Platform,
  ItemKind,
  DetectedGame,
  DriveType,
  DiskInfo,
  ScanProgress,
  ScanOptions,
  ScanError,
  ScanResults,
  UninstallAction,
  UninstallResult
} from '../shared/types'

export { SCAN_RESULTS_VERSION } from '../shared/types'

export interface GameScanner {
  platform: Platform
  scan(): Promise<DetectedGame[]>
}
