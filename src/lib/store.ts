import { create } from 'zustand'
import { api } from './api'
import { duration, plural } from './format'
import type {
  AppSettings, DetectedGame, DiskInfo, Platform, ScanError, ScanProgress, ScanResults
} from './types'

export type View = 'home' | 'library' | 'settings'
export type ScanState = 'idle' | 'running' | 'paused'
export type SortField = 'name' | 'platform' | 'path' | 'lastPlayed' | 'size'
export type LibraryTab = 'games' | 'heavy'

export interface Filters {
  search: string
  platform: Platform | ''
  drive: string
  size: string
}

const NO_FILTERS: Filters = { search: '', platform: '', drive: '', size: '' }

export interface Notice {
  text: string
  tone: 'ok' | 'error'
}

interface State {
  view: View
  ready: boolean
  scan: ScanState
  progress: ScanProgress | null
  /** Para el cronometro: descuenta el tiempo en pausa. */
  startedAt: number
  pausedAt: number
  disks: DiskInfo[]
  games: DetectedGame[]
  heavyItems: DetectedGame[]
  errors: ScanError[]
  scannedAt: number | null
  heavyScannedAt: number | null
  settings: AppSettings
  notice: Notice | null

  tab: LibraryTab
  filters: Filters
  sort: { field: SortField; asc: boolean }

  init: () => Promise<void>
  /** Vuelve a leer lo guardado: el motor omite lo que ya no existe en disco. */
  refresh: () => Promise<void>
  go: (view: View) => void
  notify: (text: string, tone?: Notice['tone']) => void
  dismiss: () => void
  update: (patch: Partial<AppSettings>) => void
  startScan: () => Promise<void>
  /** Busca y ademas analiza los discos enteros, solo esta vez. */
  analyze: () => Promise<void>
  togglePause: () => void
  cancel: () => void
  clear: () => Promise<void>
  showGame: (game: DetectedGame) => void
  setTab: (tab: LibraryTab) => void
  setFilter: (patch: Partial<Filters>) => void
  resetFilters: () => void
  sortBy: (field: SortField) => void
}

function fromResults(r: ScanResults): Partial<State> {
  return {
    games: r.games,
    heavyItems: r.heavyItems,
    disks: r.disks,
    errors: r.errors,
    scannedAt: r.scannedAt,
    heavyScannedAt: r.heavyScannedAt ?? null
  }
}

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e))

export const useStore = create<State>((set, get) => ({
  view: 'home',
  ready: false,
  scan: 'idle',
  progress: null,
  startedAt: 0,
  pausedAt: 0,
  disks: [],
  games: [],
  heavyItems: [],
  errors: [],
  scannedAt: null,
  heavyScannedAt: null,
  settings: {
    scanPaths: [],
    platformToggles: {},
    includeHeavyFolders: false,
    heavyMinBytes: 1024 ** 3,
    theme: 'system'
  },
  notice: null,

  tab: 'games',
  filters: NO_FILTERS,
  sort: { field: 'size', asc: false },

  init: async () => {
    try {
      const [settings, results] = await Promise.all([api.loadSettings(), api.loadResults()])
      set({ settings, ...(results ? fromResults(results) : {}), ready: true })
      // Lo guardado puede ser de hace dias: el espacio libre se consulta siempre.
      const disks = await api.getDisks()
      if (disks.length > 0) set({ disks })
    } catch (e) {
      set({ ready: true })
      get().notify(`No se pudieron cargar tus datos: ${message(e)}`, 'error')
    }
  },

  refresh: async () => {
    if (get().scan !== 'idle' || get().scannedAt === null) return
    try {
      const [results, disks] = await Promise.all([api.loadResults(), api.getDisks()])
      if (results && get().scan === 'idle') set({ ...fromResults(results), disks })
    } catch {
      // Es un repaso en segundo plano: lo que hay en pantalla sigue siendo valido.
    }
  },

  go: (view) => set({ view }),
  notify: (text, tone = 'ok') => set({ notice: { text, tone } }),
  dismiss: () => set({ notice: null }),

  update: (patch) => {
    const settings = { ...get().settings, ...patch }
    set({ settings })
    api.saveSettings(settings).catch((e) => get().notify(`No se guardaron los ajustes: ${message(e)}`, 'error'))
  },

  startScan: () => run(get().settings.includeHeavyFolders),
  analyze: () => run(true),

  togglePause: () => {
    const { scan, startedAt, pausedAt } = get()
    if (scan === 'running') {
      set({ scan: 'paused', pausedAt: Date.now() })
      void api.pauseScan()
    } else if (scan === 'paused') {
      set({ scan: 'running', startedAt: startedAt + (Date.now() - pausedAt) })
      void api.resumeScan()
    }
  },

  cancel: () => void api.cancelScan(),

  clear: async () => {
    try {
      await api.clearResults()
      set({ games: [], heavyItems: [], errors: [], scannedAt: null, heavyScannedAt: null })
      get().notify('Último resultado borrado.')
    } catch (e) {
      get().notify(`No se pudo borrar: ${message(e)}`, 'error')
    }
  },

  showGame: (game) =>
    set({ view: 'library', tab: 'games', filters: { ...NO_FILTERS, search: game.name } }),
  setTab: (tab) => set({ tab, filters: NO_FILTERS }),
  setFilter: (patch) => set((s) => ({ filters: { ...s.filters, ...patch } })),
  resetFilters: () => set({ filters: NO_FILTERS }),
  sortBy: (field) =>
    set(({ sort }) => ({
      // Primer clic: lo mas grande o reciente arriba, los textos de la A a la Z.
      sort: sort.field === field
        ? { field, asc: !sort.asc }
        : { field, asc: field !== 'size' && field !== 'lastPlayed' }
    }))
}))

async function run(includeHeavyFolders: boolean): Promise<void> {
  const { scan, settings, notify } = useStore.getState()
  if (scan !== 'idle') return
  useStore.setState({ scan: 'running', progress: null, notice: null, startedAt: Date.now() })
  try {
    const results = await api.startScan({ ...settings, includeHeavyFolders }, (progress) => useStore.setState({ progress }))
    if (results) {
      useStore.setState(fromResults(results))
      const found = [plural(results.games.length, 'juego', 'juegos')]
      if (includeHeavyFolders) {
        found.push(plural(results.heavyItems.length, 'carpeta o archivo grande', 'carpetas y archivos grandes'))
      }
      notify(`${found.join(' y ')} en ${duration(results.durationMs)}.`)
    } else {
      notify('Búsqueda detenida. Se conserva el resultado anterior.')
    }
  } catch (e) {
    notify(`La búsqueda falló: ${message(e)}`, 'error')
  } finally {
    useStore.setState({ scan: 'idle', progress: null })
  }
}

const GB = 1024 ** 3

export const SIZES: { id: string; label: string; min: number; max: number }[] = [
  { id: 'xl', label: 'Más de 50 GB', min: 50 * GB, max: Infinity },
  { id: 'l', label: 'De 10 a 50 GB', min: 10 * GB, max: 50 * GB },
  { id: 'm', label: 'De 1 a 10 GB', min: GB, max: 10 * GB },
  { id: 's', label: 'Menos de 1 GB', min: 0, max: GB }
]

/** Sin tildes ni mayusculas: "pokemon" encuentra "Pokémon". */
const fold = (s: string): string => s.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase()

export function visibleItems(
  items: DetectedGame[], filters: Filters, sort: { field: SortField; asc: boolean }
): DetectedGame[] {
  const query = fold(filters.search.trim())
  const size = SIZES.find((s) => s.id === filters.size)

  const compare = (a: DetectedGame, b: DetectedGame): number => {
    switch (sort.field) {
      case 'name': return a.name.localeCompare(b.name, 'es')
      case 'platform': return a.platform.localeCompare(b.platform) || b.sizeBytes - a.sizeBytes
      case 'path': return a.path.localeCompare(b.path, 'es')
      case 'lastPlayed': return (a.lastPlayed ?? 0) - (b.lastPlayed ?? 0)
      case 'size': return a.sizeBytes - b.sizeBytes
    }
  }

  return items
    .filter((g) =>
      (!filters.drive || g.drive === filters.drive) &&
      (!filters.platform || g.platform === filters.platform) &&
      (!size || (g.sizeBytes >= size.min && g.sizeBytes < size.max)) &&
      (!query || fold(g.name).includes(query) || fold(g.path).includes(query)))
    .sort((a, b) => (sort.asc ? compare(a, b) : -compare(a, b)))
}
