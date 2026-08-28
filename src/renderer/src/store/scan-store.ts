import { create } from 'zustand'
import type {
  Platform,
  ItemKind,
  DetectedGame,
  DiskInfo,
  ScanProgress,
  ScanResults,
  ScanError,
  ScanOptions,
  UninstallResult
} from '../../../shared/types'

type View = 'dashboard' | 'games' | 'scan' | 'settings'

type SortField = 'name' | 'platform' | 'size' | 'drive' | 'installed'
type SortDirection = 'asc' | 'desc'

interface Filters {
  drive: string | null
  platform: Platform | null
  search: string
  sizeClass: string | null
  sortField: SortField
  sortDirection: SortDirection
  /** Incluir en la lista lo que pesa pero no es un juego. Apagado por defecto. */
  showHeavy: boolean
}

interface ScanLogEntry {
  timestamp: number
  type: 'OK' | 'SCAN' | 'IDENT' | 'BUSY' | 'ERROR'
  message: string
}

interface AppSettings {
  scanPaths: string[]
  platformToggles: Record<Platform, boolean>
  includeHeavyFolders: boolean
  heavyMinBytes: number
}

const defaultSettings: AppSettings = {
  scanPaths: [],
  platformToggles: {
    steam: true,
    epic: true,
    gog: true,
    xbox: true,
    battlenet: true,
    ubisoft: true,
    ea: true,
    emulator: true,
    other: true
  },
  includeHeavyFolders: false,
  heavyMinBytes: 1024 ** 3
}

interface ScanStore {
  // State
  view: View
  scanning: boolean
  paused: boolean
  /** Se pidio cancelar y el escaneo aun se esta desmontando. */
  cancelling: boolean
  progress: ScanProgress | null
  disks: DiskInfo[]
  games: DetectedGame[]
  heavyItems: DetectedGame[]
  scanErrors: ScanError[]
  scannedAt: number | null
  filters: Filters
  scanLog: ScanLogEntry[]
  scanElapsed: number
  pagination: { page: number; pageSize: number }
  settings: AppSettings

  // Actions
  setView: (view: View) => void
  setProgress: (progress: ScanProgress | null) => void
  setResults: (results: ScanResults) => void
  setDisks: (disks: DiskInfo[]) => void
  setFilter: (key: keyof Filters, value: string | null) => void
  toggleShowHeavy: () => void
  visibleItems: () => DetectedGame[]
  addScanLog: (entry: ScanLogEntry) => void
  clearScanLog: () => void
  setScanElapsed: (elapsed: number) => void
  setPage: (page: number) => void
  setPageSize: (size: number) => void
  setSettings: (settings: Partial<AppSettings>) => void
  persistSettings: () => void
  addScanPath: (path: string) => void
  removeScanPath: (path: string) => void
  togglePlatform: (platform: Platform) => void
  toggleSort: (field: SortField) => void
  runScan: () => Promise<void>
  togglePause: () => void
  cancelScan: () => void
}

export function itemKind(item: DetectedGame): ItemKind {
  return item.kind || 'game'
}

/** Tope de lineas del log en pantalla. */
const MAX_LOG_ENTRIES = 400

/** El escaneo vive en el store para que el boton del sidebar y la vista Scan compartan estado. */
let unsubscribeProgress: (() => void) | null = null

export const useScanStore = create<ScanStore>((set, get) => ({
  view: 'dashboard',
  scanning: false,
  paused: false,
  cancelling: false,
  progress: null,
  disks: [],
  games: [],
  heavyItems: [],
  scanErrors: [],
  scannedAt: null,
  filters: {
    drive: null,
    platform: null,
    search: '',
    sizeClass: null,
    sortField: 'size',
    sortDirection: 'desc',
    showHeavy: false
  },
  scanLog: [],
  scanElapsed: 0,
  pagination: { page: 1, pageSize: 10 },
  settings: defaultSettings,

  setView: (view) => set({ view }),
  setProgress: (progress) => set({ progress }),
  setResults: (results) =>
    set({
      games: results.games,
      heavyItems: results.heavyItems || [],
      disks: results.disks,
      scanErrors: results.errors || [],
      scannedAt: results.scannedAt,
      scanning: false,
      paused: false,
      cancelling: false,
      progress: null
    }),
  setDisks: (disks) => set({ disks }),
  setFilter: (key, value) =>
    set((state) => ({
      filters: { ...state.filters, [key]: value },
      pagination: { ...state.pagination, page: 1 }
    })),
  toggleShowHeavy: () =>
    set((state) => ({
      filters: { ...state.filters, showHeavy: !state.filters.showHeavy },
      pagination: { ...state.pagination, page: 1 }
    })),

  visibleItems: () => {
    const { games, heavyItems, filters } = get()
    const source = filters.showHeavy ? [...games, ...heavyItems] : games

    const filtered = source.filter((g) => {
      if (filters.drive && g.drive !== filters.drive) return false
      if (filters.platform && g.platform !== filters.platform) return false
      if (filters.search && !g.name.toLowerCase().includes(filters.search.toLowerCase()))
        return false
      if (filters.sizeClass) {
        const gb = g.sizeBytes / (1024 ** 3)
        switch (filters.sizeClass) {
          case '<1': if (gb >= 1) return false; break
          case '1-10': if (gb < 1 || gb >= 10) return false; break
          case '10-50': if (gb < 10 || gb >= 50) return false; break
          case '50-100': if (gb < 50 || gb >= 100) return false; break
          case '>100': if (gb < 100) return false; break
        }
      }
      return true
    })

    const dir = filters.sortDirection === 'asc' ? 1 : -1
    filtered.sort((a, b) => {
      switch (filters.sortField) {
        case 'name': return dir * a.name.localeCompare(b.name)
        case 'platform': return dir * a.platform.localeCompare(b.platform)
        case 'size': return dir * (a.sizeBytes - b.sizeBytes)
        case 'drive': return dir * a.drive.localeCompare(b.drive)
        case 'installed': return dir * ((a.lastPlayed || 0) - (b.lastPlayed || 0))
        default: return 0
      }
    })
    return filtered
  },

  addScanLog: (entry) =>
    set((state) => {
      // El escaneo de carpetas pesadas emite una linea por carpeta: sin tope el log
      // crece a miles de entradas y el render se arrastra.
      const next = [...state.scanLog, entry]
      return { scanLog: next.length > MAX_LOG_ENTRIES ? next.slice(-MAX_LOG_ENTRIES) : next }
    }),
  clearScanLog: () => set({ scanLog: [], scanElapsed: 0 }),
  setScanElapsed: (elapsed) => set({ scanElapsed: elapsed }),
  setPage: (page) =>
    set((state) => ({ pagination: { ...state.pagination, page } })),
  setPageSize: (size) =>
    set((state) => ({ pagination: { ...state.pagination, pageSize: size, page: 1 } })),
  setSettings: (settings) =>
    set((state) => ({ settings: { ...state.settings, ...settings } })),
  persistSettings: () => {
    window.api.saveSettings(get().settings)
  },
  addScanPath: (path) =>
    set((state) => ({
      settings: { ...state.settings, scanPaths: [...state.settings.scanPaths, path] }
    })),
  removeScanPath: (path) =>
    set((state) => ({
      settings: {
        ...state.settings,
        scanPaths: state.settings.scanPaths.filter((p) => p !== path)
      }
    })),
  togglePlatform: (platform) =>
    set((state) => ({
      settings: {
        ...state.settings,
        platformToggles: {
          ...state.settings.platformToggles,
          [platform]: !state.settings.platformToggles[platform]
        }
      }
    })),
  toggleSort: (field) =>
    set((state) => ({
      filters: {
        ...state.filters,
        sortField: field,
        sortDirection: state.filters.sortField === field
          ? (state.filters.sortDirection === 'asc' ? 'desc' : 'asc')
          : 'desc'
      },
      pagination: { ...state.pagination, page: 1 }
    })),

  runScan: async () => {
    if (get().scanning) return

    const { settings, clearScanLog, addScanLog } = get()
    clearScanLog()
    set({ scanning: true, paused: false, cancelling: false, progress: null, scanErrors: [] })

    addScanLog({ timestamp: Date.now(), type: 'SCAN', message: 'Initiating full system scan...' })

    unsubscribeProgress?.()
    unsubscribeProgress = window.api.onScanProgress((prog) => {
      set({ progress: prog })
      get().addScanLog({
        timestamp: Date.now(),
        type: prog.level === 'error' ? 'ERROR' : prog.detail ? 'IDENT' : 'SCAN',
        message: prog.detail ? `${prog.phase} — ${prog.detail}` : prog.phase
      })
    })

    const options: ScanOptions = {
      platformToggles: settings.platformToggles,
      scanPaths: settings.scanPaths,
      includeHeavyFolders: settings.includeHeavyFolders,
      heavyMinBytes: settings.heavyMinBytes
    }

    try {
      const results = await window.api.startScan(options)

      if (results?.cancelled) {
        // Un escaneo cancelado trae tamanos a medias: se descarta y se conserva lo anterior.
        get().addScanLog({
          timestamp: Date.now(),
          type: 'ERROR',
          message: 'Scan cancelled. Previous results kept.'
        })
        set({ scanning: false, paused: false, cancelling: false, progress: null })
      } else if (results) {
        get().setResults(results)
        get().addScanLog({
          timestamp: Date.now(),
          type: 'OK',
          message: `Scan complete. ${results.games.length} games detected across ${results.disks.length} volumes.`
        })
        for (const err of results.errors || []) {
          get().addScanLog({
            timestamp: Date.now(),
            type: 'ERROR',
            message: `${err.source}: ${err.message}`
          })
        }
      }
    } catch (err) {
      get().addScanLog({ timestamp: Date.now(), type: 'ERROR', message: `Scan failed: ${err}` })
      set({ scanning: false, paused: false, cancelling: false, progress: null })
    } finally {
      set({ scanning: false, cancelling: false })
      unsubscribeProgress?.()
      unsubscribeProgress = null
    }
  },

  togglePause: () => {
    const { scanning, paused } = get()
    if (!scanning) return

    if (paused) {
      window.api.resumeScan()
      set({ paused: false })
    } else {
      window.api.pauseScan()
      set({ paused: true })
    }
  },

  cancelScan: () => {
    if (!get().scanning || get().cancelling) return
    window.api.cancelScan()
    // Marcar el estado enseguida: algunas consultas al sistema tardan en desmontarse y
    // sin esto la vista seguiria diciendo "Scan in Progress" como si no hubieras pulsado.
    set({ paused: false, cancelling: true })
    get().addScanLog({ timestamp: Date.now(), type: 'BUSY', message: 'Cancelling scan...' })
  }
}))

export type {
  DiskInfo, DetectedGame, ScanProgress, ScanResults, ScanError, ScanOptions, UninstallResult,
  Platform, ItemKind, View, Filters, ScanLogEntry, AppSettings,
  SortField, SortDirection
}
