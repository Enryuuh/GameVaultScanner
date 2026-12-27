import { create } from 'zustand'
import { api } from './api'
import { duration, plural } from './format'
import type {
  AppSettings, Changes, CleanupItem, DetectedGame, DiskInfo, MoveReport, OtherItem, Platform, ScanError, ScanProgress,
  ScanResults
} from './types'

export type View = 'home' | 'library' | 'space' | 'settings'
export type ScanState = 'idle' | 'running' | 'paused'
export type SortField = 'name' | 'platform' | 'path' | 'lastPlayed' | 'size'
export type LibraryTab = 'games' | 'heavy'
export interface Sort {
  field: SortField
  asc: boolean
}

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
  /** `null` hasta que se mide: va aparte de la busqueda. */
  cleanup: CleanupItem[] | null
  /** Lo que no son juegos, por disco. Vale hasta la siguiente busqueda. */
  others: Partial<Record<string, OtherItem[] | 'measuring' | 'failed'>>
  changes: Changes | null
  moves: MoveReport | null
  errors: ScanError[]
  scannedAt: number | null
  heavyScannedAt: number | null
  settings: AppSettings
  notice: Notice | null

  tab: LibraryTab
  filters: Filters
  sort: Sort
  /** Carpetas abiertas en el arbol, por ruta. */
  expanded: ReadonlySet<string>
  /** Juegos elegidos para sumar lo que ocupan, por ruta. */
  selected: ReadonlySet<string>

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
  toggleFolder: (path: string) => void
  select: (paths: string[], on: boolean) => void
  measureOthers: (drive: string) => Promise<void>
  loadMoves: () => Promise<void>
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

/** Los ajustes se guardan de uno en uno: dos a la vez dejan el archivo a medias. */
let saving: Promise<void> = Promise.resolve()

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
  cleanup: null,
  others: {},
  changes: null,
  moves: null,
  errors: [],
  scannedAt: null,
  heavyScannedAt: null,
  settings: {
    scanPaths: [],
    platformToggles: {},
    includeHeavyFolders: false,
    heavyMinBytes: 1024 ** 3,
    theme: 'system',
    checkRequirements: false
  },
  notice: null,

  tab: 'games',
  filters: NO_FILTERS,
  sort: { field: 'size', asc: false },
  expanded: new Set(),
  selected: new Set(),

  init: async () => {
    try {
      const [{ settings, recovered }, results] = await Promise.all([api.loadSettings(), api.loadResults()])
      set({ settings, ...(results ? fromResults(results) : {}), ready: true })
      if (recovered === 'backup') {
        get().notify('El archivo de ajustes estaba dañado. Se ha recuperado la copia.')
      } else if (recovered) {
        get().notify('El archivo de ajustes estaba dañado y no había copia. Revisa tus tiendas y carpetas en Ajustes.', 'error')
      }
      // Lo guardado puede ser de hace dias: el espacio libre se consulta siempre.
      const disks = await api.getDisks()
      if (disks.length > 0) set({ disks })
      void measureCleanup()
      void loadChanges()
      void get().loadMoves()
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
      // Quiza vuelve de vaciar una de estas carpetas.
      if (get().view === 'space') {
        void measureCleanup()
        void get().loadMoves()
      }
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
    saving = saving
      .then(() => api.saveSettings(get().settings))
      .catch((e) => get().notify(`No se guardaron los ajustes: ${message(e)}`, 'error'))
    // El motor lee el permiso del archivo: hay que esperar a que este guardado.
    if (patch.checkRequirements !== undefined) {
      set({ moves: null })
      void saving.then(get().loadMoves)
    }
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
      set({
        games: [], heavyItems: [], cleanup: null, others: {}, changes: null, moves: null, errors: [], scannedAt: null,
        heavyScannedAt: null, selected: new Set()
      })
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
    })),
  toggleFolder: (path) =>
    set((s) => {
      const expanded = new Set(s.expanded)
      if (!expanded.delete(path)) expanded.add(path)
      return { expanded }
    }),
  select: (paths, on) =>
    set((s) => {
      const selected = new Set(s.selected)
      for (const path of paths) on ? selected.add(path) : selected.delete(path)
      return { selected }
    }),

  measureOthers: async (drive) => {
    const { others, scannedAt } = get()
    if (others[drive]) return
    const put = (items: OtherItem[] | 'measuring' | 'failed'): void => set((s) => ({ others: { ...s.others, [drive]: items } }))
    put('measuring')
    try {
      const items = await api.otherFiles(drive)
      // Si entre tanto hubo otra busqueda, esto ya no cuadra con sus juegos.
      if (get().scannedAt === scannedAt) put(items)
    } catch (e) {
      put('failed')
      get().notify(`No se pudo medir el disco ${drive}: ${message(e)}`, 'error')
    }
  },

  loadMoves: async () => {
    const asked = ++moveRequests
    if (!get().settings.checkRequirements || get().scannedAt === null) return
    let moves: MoveReport
    try {
      moves = await api.findMoves()
    } catch (e) {
      moves = { moves: [], unknown: [], error: message(e) }
    }
    if (asked === moveRequests) set({ moves })
  }
}))

/** Solo vale la respuesta a la ultima peticion. */
let moveRequests = 0

/** Es un extra: si falla, la portada se queda sin ese apartado. */
async function loadChanges(): Promise<void> {
  const changes = await api.findChanges().catch(() => null)
  if (useStore.getState().scannedAt !== null) useStore.setState({ changes })
}

let measuring = false
let measureAgain = false

/** Restos y caches. Si se pide a mitad de una medicion, se repite al acabar. */
async function measureCleanup(): Promise<void> {
  if (useStore.getState().scannedAt === null) return
  if (measuring) {
    measureAgain = true
    return
  }
  measuring = true
  try {
    do {
      measureAgain = false
      const cleanup = await api.findCleanup()
      if (useStore.getState().scannedAt !== null) useStore.setState({ cleanup })
    } while (measureAgain)
  } catch (e) {
    useStore.setState((s) => ({ cleanup: s.cleanup ?? [] }))
    useStore.getState().notify(`No se pudieron medir los restos y las cachés: ${message(e)}`, 'error')
  } finally {
    measuring = false
  }
}

async function run(includeHeavyFolders: boolean): Promise<void> {
  const { scan, settings, notify } = useStore.getState()
  if (scan !== 'idle') return
  useStore.setState({ scan: 'running', progress: null, notice: null, startedAt: Date.now() })
  try {
    const results = await api.startScan({ ...settings, includeHeavyFolders }, (progress) => useStore.setState({ progress }))
    if (results) {
      useStore.setState({ ...fromResults(results), others: {} })
      void measureCleanup()
      void loadChanges()
      void useStore.getState().loadMoves()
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
const SIX_MONTHS = 182 * 24 * 60 * 60 * 1000

/** Juegos grandes sin abrir hace tiempo. Sin fecha no se sugiere: puede ser recien instalado. */
export function forgotten(games: DetectedGame[]): DetectedGame[] {
  const limit = Date.now() - SIX_MONTHS
  return games.filter((g) => g.sizeBytes >= GB && g.lastPlayed != null && g.lastPlayed < limit)
}

export const totalBytes = (items: { sizeBytes: number }[]): number => items.reduce((sum, i) => sum + i.sizeBytes, 0)

/** Copias del mismo juego en dos tiendas, por ruta. Los emuladores no cuentan: comparten nombre a menudo. */
export function copies(games: DetectedGame[]): Map<string, DetectedGame[]> {
  const byName = new Map<string, DetectedGame[]>()
  for (const game of games) {
    const name = fold(game.name).replace(/[^\p{L}\p{N}]+/gu, '')
    if (game.platform === 'emulator' || name.length < 3) continue
    byName.set(name, [...(byName.get(name) ?? []), game])
  }
  const found = [...byName.values()].filter((group) => group.length > 1)
  return new Map(found.flatMap((group) => group.map((game) => [game.path, group.filter((g) => g !== game)])))
}

/** Lo que se podria quitar: restos, caches, juegos olvidados y copias. De cada juego repetido se conserva uno. */
export function spareBytes(cleanup: CleanupItem[], games: DetectedGame[]): number {
  const spare = new Set(forgotten(games))
  for (const [path, others] of copies(games)) {
    const game = games.find((g) => g.path === path)!
    const kept = others.some((o) => o.sizeBytes > game.sizeBytes || (o.sizeBytes === game.sizeBytes && o.path < path))
    if (kept) spare.add(game)
  }
  return totalBytes(cleanup) + totalBytes([...spare])
}

export const SIZES: { id: string; label: string; min: number; max: number }[] = [
  { id: 'xl', label: 'Más de 50 GB', min: 50 * GB, max: Infinity },
  { id: 'l', label: 'De 10 a 50 GB', min: 10 * GB, max: 50 * GB },
  { id: 'm', label: 'De 1 a 10 GB', min: GB, max: 10 * GB },
  { id: 's', label: 'Menos de 1 GB', min: 0, max: GB }
]

/** Sin tildes ni mayusculas: "pokemon" encuentra "Pokémon". */
const fold = (s: string): string => s.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase()

function comparator(sort: Sort): (a: DetectedGame, b: DetectedGame) => number {
  const compare = (a: DetectedGame, b: DetectedGame): number => {
    switch (sort.field) {
      case 'name': return a.name.localeCompare(b.name, 'es')
      case 'platform': return a.platform.localeCompare(b.platform) || b.sizeBytes - a.sizeBytes
      case 'path': return a.path.localeCompare(b.path, 'es')
      case 'lastPlayed': return (a.lastPlayed ?? 0) - (b.lastPlayed ?? 0)
      case 'size': return a.sizeBytes - b.sizeBytes
    }
  }
  return (a, b) => (sort.asc ? compare(a, b) : -compare(a, b))
}

export function visibleItems(items: DetectedGame[], filters: Filters, sort: Sort): DetectedGame[] {
  const query = fold(filters.search.trim())
  const size = SIZES.find((s) => s.id === filters.size)
  return items
    .filter((g) =>
      (!filters.drive || g.drive === filters.drive) &&
      (!filters.platform || g.platform === filters.platform) &&
      (!size || (g.sizeBytes >= size.min && g.sizeBytes < size.max)) &&
      (!query || fold(g.name).includes(query) || fold(g.path).includes(query)))
    .sort(comparator(sort))
}

export interface TreeRow {
  item: DetectedGame
  depth: number
  hasChildren: boolean
}

/** Cada carpeta dentro de la que la contiene. Solo salen las que cuelgan de una abierta. */
export function treeRows(items: DetectedGame[], expanded: ReadonlySet<string>, sort: Sort): TreeRow[] {
  const listed = new Set(items.map((i) => i.path.toLowerCase()))
  const inside = new Map<string, DetectedGame[]>()
  for (const item of items) {
    let parent = item.path.toLowerCase()
    do {
      parent = parent.slice(0, Math.max(0, parent.lastIndexOf('\\')))
    } while (parent && !listed.has(parent))
    inside.set(parent, [...(inside.get(parent) ?? []), item])
  }
  const order = comparator(sort)
  const rows: TreeRow[] = []
  const add = (parent: string, depth: number): void => {
    for (const item of (inside.get(parent) ?? []).sort(order)) {
      const key = item.path.toLowerCase()
      rows.push({ item, depth, hasChildren: inside.has(key) })
      if (expanded.has(item.path)) add(key, depth + 1)
    }
  }
  add('', 0)
  return rows
}
