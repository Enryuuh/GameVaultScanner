import { useMemo } from 'react'
import { ChevronDown, ChevronUp, FolderOpen, Search, Trash2 } from 'lucide-react'
import { api } from '../lib/api'
import { ago, bytes, date, plural, toCSV, toJSON } from '../lib/format'
import { platformName, PLATFORMS } from '../lib/platforms'
import { SIZES, useStore, visibleItems, type LibraryTab, type SortField } from '../lib/store'
import type { DetectedGame } from '../lib/types'
import Cover from '../ui/Cover'
import Segmented from '../ui/Segmented'
import { askUninstall } from '../ui/UninstallDialog'

export default function Library() {
  const { games, heavyItems, scannedAt, heavyScannedAt, tab, filters, sort, scan } = useStore()
  const { setTab, setFilter, resetFilters, startScan, analyze } = useStore.getState()

  const source = tab === 'games' ? games : heavyItems
  const items = useMemo(() => visibleItems(source, filters, sort), [source, filters, sort])
  const drives = useMemo(() => [...new Set(source.map((g) => g.drive))].sort(), [source])
  const platforms = useMemo(() => PLATFORMS.filter((p) => games.some((g) => g.platform === p.id)), [games])

  if (scannedAt === null) {
    return (
      <Empty title="Aún no has buscado tus juegos" text="Cuando termines la primera búsqueda aparecerán aquí.">
        <button className="btn btn-primary" disabled={scan !== 'idle'} onClick={startScan}>
          Buscar juegos
        </button>
      </Empty>
    )
  }

  const filtering = Object.values(filters).some(Boolean)
  const total = items.reduce((sum, g) => sum + g.sizeBytes, 0)

  return (
    <div className="page">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="mr-auto text-3xl font-semibold tracking-tight">Biblioteca</h1>
        <Segmented<LibraryTab>
          label="Qué mostrar"
          value={tab}
          onChange={setTab}
          options={[
            { id: 'games', label: `Juegos (${games.length})` },
            { id: 'heavy', label: `Carpetas y archivos (${heavyItems.length})` }
          ]}
        />
      </div>

      {tab === 'heavy' && heavyItems.length === 0 ? (
        <Empty
          title={heavyScannedAt ? 'No hay carpetas ni archivos tan grandes' : 'Mira también lo que no son juegos'}
          text={
            heavyScannedAt
              ? 'Puedes bajar el tamaño mínimo en Ajustes y volver a analizar.'
              : 'El análisis completo recorre tus discos y lista las carpetas y archivos que más ocupan. En discos mecánicos puede tardar varios minutos.'
          }
        >
          <button className="btn btn-primary" disabled={scan !== 'idle'} onClick={analyze}>
            Analizar mis discos
          </button>
        </Empty>
      ) : (
        <>
          <div className="mt-5 flex flex-wrap gap-2">
            <label className="relative min-w-56 flex-1">
              <Search size={16} className="absolute top-1/2 left-3 -translate-y-1/2 text-soft" aria-hidden="true" />
              <input
                type="search"
                className="field w-full pl-9 select-text"
                placeholder="Buscar por nombre o carpeta"
                aria-label="Buscar por nombre o carpeta"
                value={filters.search}
                onChange={(e) => setFilter({ search: e.target.value })}
              />
            </label>
            {tab === 'games' && (
              <Select
                label="Tienda"
                value={filters.platform}
                all="Todas las tiendas"
                options={platforms}
                onChange={(platform) => setFilter({ platform: platform as typeof filters.platform })}
              />
            )}
            <Select
              label="Disco"
              value={filters.drive}
              all="Todos los discos"
              options={drives.map((d) => ({ id: d, label: `Disco ${d}` }))}
              onChange={(drive) => setFilter({ drive })}
            />
            <Select
              label="Tamaño"
              value={filters.size}
              all="Cualquier tamaño"
              options={SIZES}
              onChange={(size) => setFilter({ size })}
            />
          </div>

          <div className="mt-4 mb-2 flex h-9 items-center gap-2 text-soft">
            <span className="num">
              {/* Una carpeta grande puede contener otra de la lista: sumarlas daria de mas. */}
              {tab === 'games' ? `${plural(items.length, 'juego', 'juegos')}, ${bytes(total)}` : plural(items.length, 'resultado', 'resultados')}
              {tab === 'heavy' && heavyScannedAt && `, análisis de ${ago(heavyScannedAt)}`}
            </span>
            {filtering && (
              <button className="btn text-accent hover:underline" onClick={resetFilters}>
                Quitar filtros
              </button>
            )}
            {tab === 'heavy' && (
              <button className="btn btn-plain" disabled={scan !== 'idle'} onClick={analyze}>
                Volver a analizar
              </button>
            )}
            <span className="ml-auto text-sm">Exportar</span>
            <ExportButton items={items} format="csv" />
            <ExportButton items={items} format="json" />
          </div>

          {items.length === 0 ? (
            <Empty title="Nada coincide con estos filtros" text="Prueba con otra búsqueda o quita algún filtro." />
          ) : (
            <Table items={items} showPlatform={tab === 'games'} />
          )}
        </>
      )}
    </div>
  )
}

function Empty({ title, text, children }: { title: string; text: string; children?: React.ReactNode }) {
  return (
    <div className="mx-auto max-w-md py-24 text-center">
      <h2 className="text-xl font-semibold">{title}</h2>
      <p className="mt-2 mb-6 text-soft">{text}</p>
      {children}
    </div>
  )
}

function Select({ label, value, all, options, onChange }: {
  label: string
  value: string
  all: string
  options: { id: string; label: string }[]
  onChange: (value: string) => void
}) {
  return (
    <span className="relative">
      <select
        className="field w-full appearance-none pr-9"
        aria-label={label}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      >
        <option value="">{all}</option>
        {options.map((o) => (
          <option key={o.id} value={o.id}>{o.label}</option>
        ))}
      </select>
      <ChevronDown size={16} className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-soft" aria-hidden="true" />
    </span>
  )
}

function ExportButton({ items, format }: { items: DetectedGame[]; format: 'csv' | 'json' }) {
  const notify = useStore((s) => s.notify)
  const save = async (): Promise<void> => {
    try {
      const path = await api.exportFile(`gamevault.${format}`, format === 'csv' ? toCSV(items) : toJSON(items))
      if (path) notify(`Guardado en ${path}`)
    } catch (e) {
      notify(String(e), 'error')
    }
  }
  return (
    <button className="btn btn-plain" disabled={items.length === 0} onClick={save}>
      {format.toUpperCase()}
    </button>
  )
}

const COLUMNS: { field: SortField; label: string; className?: string }[] = [
  { field: 'name', label: 'Nombre' },
  { field: 'platform', label: 'Tienda', className: 'w-28' },
  { field: 'path', label: 'Ubicación', className: 'w-[30%] max-lg:hidden' },
  { field: 'lastPlayed', label: 'Última vez', className: 'w-32' },
  { field: 'size', label: 'Tamaño', className: 'w-36' }
]

function Table({ items, showPlatform }: { items: DetectedGame[]; showPlatform: boolean }) {
  const { sort, sortBy } = useStore()
  const columns = COLUMNS.filter((c) => showPlatform || (c.field !== 'platform' && c.field !== 'lastPlayed'))

  return (
    <table className="w-full table-fixed border-separate border-spacing-0">
      <thead>
        <tr>
          {columns.map(({ field, label, className = '' }) => {
            const active = sort.field === field
            const Arrow = sort.asc ? ChevronUp : ChevronDown
            return (
              <th
                key={field}
                aria-sort={active ? (sort.asc ? 'ascending' : 'descending') : 'none'}
                className={`sticky top-0 z-10 border-b border-line bg-bg px-2 text-left ${className}`}
              >
                <button
                  onClick={() => sortBy(field)}
                  className={`flex h-10 w-full items-center gap-1 text-sm font-medium hover:text-ink ${active ? 'text-ink' : 'text-soft'} ${field === 'size' ? 'justify-end' : ''}`}
                >
                  {label}
                  {active && <Arrow size={14} aria-hidden="true" />}
                </button>
              </th>
            )
          })}
          <th className="sticky top-0 z-10 w-24 border-b border-line bg-bg">
            <span className="sr-only">Acciones</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {items.map((item) => (
          <Row key={`${item.kind}-${item.path}`} item={item} showPlatform={showPlatform} />
        ))}
      </tbody>
    </table>
  )
}

function Row({ item, showPlatform }: { item: DetectedGame; showPlatform: boolean }) {
  const notify = useStore((s) => s.notify)
  const cell = 'border-b border-line/70 px-2 py-2 group-hover:bg-fill/50 transition-colors'
  const open = (path: string): void => void api.openPath(path).catch((e) => notify(String(e), 'error'))

  return (
    <tr className="group">
      <td className={cell}>
        <div className="flex items-center gap-3">
          <Cover item={item} className={item.kind === 'game' ? 'h-12 w-9' : 'size-9'} />
          <span className="truncate font-medium" title={item.name}>{item.name}</span>
        </div>
      </td>
      {showPlatform && <td className={`${cell} text-soft`}>{platformName(item.platform)}</td>}
      <td className={`${cell} truncate text-sm text-soft max-lg:hidden`} title={item.path}>
        {item.path}
      </td>
      {showPlatform && (
        <td className={`${cell} text-sm text-soft`}>{item.lastPlayed ? date(item.lastPlayed) : ''}</td>
      )}
      <td className={`${cell} num text-right font-semibold`}>
        {bytes(item.sizeBytes)}
        {item.workshop && (
          <button
            className="block w-full text-right text-xs font-normal text-soft hover:text-ink hover:underline"
            title="Abrir la carpeta de Workshop"
            onClick={() => open(item.workshop!.path)}
          >
            {bytes(item.workshop.sizeBytes)} de Workshop
          </button>
        )}
      </td>
      <td className={`${cell} text-right whitespace-nowrap`}>
        <button className="icon-btn" title="Abrir carpeta" aria-label={`Abrir la carpeta de ${item.name}`} onClick={() => open(item.path)}>
          <FolderOpen size={17} />
        </button>
        {item.kind === 'game' && (
          <button
            className="icon-btn hover:text-danger!"
            title="Desinstalar"
            aria-label={`Desinstalar ${item.name}`}
            onClick={() => askUninstall(item)}
          >
            <Trash2 size={17} />
          </button>
        )}
      </td>
    </tr>
  )
}
