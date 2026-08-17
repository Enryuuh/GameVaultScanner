import type { Platform, DetectedGame } from '../shared/types'

export type {
  Platform,
  DetectedGame,
  DiskInfo,
  ScanProgress,
  ScanResults,
  UninstallAction,
  UninstallResult
} from '../shared/types'

export interface GameScanner {
  platform: Platform
  scan(): Promise<DetectedGame[]>
}
