import { useEffect, useMemo, useRef } from 'react'
import { ChevronDown, ChevronRight, ChevronUp, FolderOpen, Search, Trash2 } from 'lucide-react'
import { api } from '../lib/api'
import { ago, bytes, date, list, plural, toCSV, toJSON } from '../lib/format'
import { platformName, PLATFORMS } from '../lib/platforms'
import { copies, SIZES, totalBytes, treeRows, useStore, visibleItems, type LibraryTab, type SortField, type TreeRow } from '../lib/store'
import type { DetectedGame } from '../lib/types'
import Cover from '../ui/Cover'
import Empty from '../ui/Empty'
import Segmented from '../ui/Segmented'
import { askUninstall } from '../ui/UninstallDialog'

export default function Library() {
  const { games, heavyItems, scannedAt, heavyScannedAt, tab, filters, sort, expanded, scan } = useStore()
  const { setTab, setFilter, resetFilters, startScan, analyze } = useStore.getState()

  const source = tab === 'games' ? games : heavyItems
  const items = useMemo(() => visibleItems(source, filters, sort), [source, filters, sort])
  // Al filtrar se busca en todas las carpetas, esten abiertas o no: la lista sale plana.
  const asTree = tab === 'heavy' && !filters.search && !filters.size
  const rows = useMemo<TreeRow[]>(
    () => (asTree ? treeRows(items, expanded, sort) : items.map((item) => ({ item, depth: 0, hasChildren: false }))),
    [asTree, items, expanded, sort]
  )
  const twins = useMemo(() => copies(games), [games])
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
                title="Ctrl + F"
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
              {tab === 'games' ? `${plural(items.length, 'juego', 'juegos')}, ${bytes(totalBytes(items))}` : plural(items.length, 'resultado', 'resultados')}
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
            <Table rows={rows} tree={asTree} twins={twins} showPlatform={tab === 'games'} />
          )}
          {tab === 'games' && <Selection visible={items} />}
        </>
      )}
    </div>
  )
}

/** Cuanto suman los juegos elegidos y como quedarian los discos sin ellos. */
function Selection({ visible }: { visible: DetectedGame[] }) {
  const { games, disks, selected, select } = useStore()
  const chosen = games.filter((g) => selected.has(g.path))
  if (chosen.length === 0) return null
  const hidden = chosen.filter((g) => !visible.includes(g)).length
  const after = disks.flatMap((disk) => {
    const freed = totalBytes(chosen.filter((g) => g.drive === disk.drive))
    return freed > 0 ? [`${bytes(disk.freeBytes + freed)} en ${disk.drive.charAt(0)}`] : []
  })
  return (
    <div className="floating sticky bottom-5 z-20 mt-5 flex w-fit max-w-full items-center gap-6 rounded-xl py-3 pr-3 pl-5" role="status">
      <div className="num min-w-0 flex-1">
        <p className="font-semibold">
          {plural(chosen.length, 'juego elegido', 'juegos elegidos')}, {bytes(totalBytes(chosen))}
          {hidden > 0 && <span className="font-normal text-soft"> ({plural(hidden, 'oculto', 'ocultos')} por los filtros)</span>}
        </p>
        {after.length > 0 && <p className="text-sm text-soft">Sin ellos te quedarían libres {list(after)}.</p>}
      </div>
      <button className="btn btn-plain" onClick={() => select([...selected], false)}>
        Quitar selección
      </button>
    </div>
  )
}

function Check({ label, checked, mixed = false, onChange }: {
  label: string
  checked: boolean
  mixed?: boolean
  onChange: (on: boolean) => void
}) {
  const box = useRef<HTMLInputElement>(null)
  // `indeterminate` no existe como atributo: solo se puede poner desde codigo.
  useEffect(() => {
    box.current!.indeterminate = mixed
  }, [mixed])
  return (
    // La etiqueta agranda la zona de clic a toda la celda.
    <label className="grid size-9 place-items-center">
      <input
        ref={box}
        type="checkbox"
        className="size-4 accent-accent"
        aria-label={label}
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
    </label>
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
      const content = format === 'csv' ? toCSV(items, await api.csvFormat()) : toJSON(items)
      const path = await api.exportFile(`gamevault.${format}`, content)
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
  { field: 'platform', label: 'Tienda', className: 'w-28 max-[48rem]:hidden' },
  { field: 'path', label: 'Ubicación', className: 'w-[30%] max-lg:hidden' },
  { field: 'lastPlayed', label: 'Última vez', className: 'w-32 max-[48rem]:hidden' },
  // Por debajo de 32rem (texto al 200 %) se estrechan las demas para que se lea el nombre.
  { field: 'size', label: 'Tamaño', className: 'w-36 max-[32rem]:w-26' }
]

function Table({ rows, tree, twins, showPlatform }: {
  rows: TreeRow[]
  tree: boolean
  twins: Map<string, DetectedGame[]>
  showPlatform: boolean
}) {
  const { sort, sortBy, selected, select } = useStore()
  const paths = rows.map((r) => r.item.path)
  const chosen = paths.filter((p) => selected.has(p)).length
  const columns = COLUMNS.filter((c) => showPlatform || (c.field !== 'platform' && c.field !== 'lastPlayed'))

  return (
    <table className="w-full table-fixed border-separate border-spacing-0">
      <thead>
        <tr>
          {showPlatform && (
            <th className="sticky top-0 z-10 w-11 border-b border-line bg-bg max-[32rem]:w-8">
              <Check
                label="Elegir todos los juegos de la lista"
                checked={chosen === paths.length}
                mixed={chosen > 0 && chosen < paths.length}
                onChange={(on) => select(paths, on)}
              />
            </th>
          )}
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
        {rows.map((row) => (
          <Row
            key={`${row.item.kind}-${row.item.path}`}
            {...row}
            tree={tree}
            twins={showPlatform ? twins.get(row.item.path) : undefined}
            showPlatform={showPlatform}
          />
        ))}
      </tbody>
    </table>
  )
}

function Row({ item, depth, hasChildren, tree, twins, showPlatform }: TreeRow & {
  tree: boolean
  twins?: DetectedGame[]
  showPlatform: boolean
}) {
  const notify = useStore((s) => s.notify)
  const toggleFolder = useStore((s) => s.toggleFolder)
  const isOpen = useStore((s) => s.expanded.has(item.path))
  const isChosen = useStore((s) => s.selected.has(item.path))
  const select = useStore((s) => s.select)
  const cell = 'border-b border-line/70 px-2 py-2 group-hover:bg-fill/50 transition-colors'
  const open = (path: string): void => void api.openPath(path).catch((e) => notify(String(e), 'error'))

  const label = (
    <>
      <Cover item={item} className={item.kind === 'game' ? 'h-12 w-9' : 'size-9'} />
      <span className="min-w-0">
        <span className="block truncate font-medium" title={item.name}>{item.name}</span>
        {twins && (
          <span className="block truncate text-xs text-soft">
            También en {twins.map((g) => `${platformName(g.platform)}, disco ${g.drive.charAt(0)}`).join(' y ')}
          </span>
        )}
      </span>
    </>
  )
  return (
    <tr className="group">
      {showPlatform && (
        <td className={cell}>
          <span className="-ml-2 block">
            <Check label={`Elegir ${item.name}`} checked={isChosen} onChange={(on) => select([item.path], on)} />
          </span>
        </td>
      )}
      <td className={cell}>
        {hasChildren ? (
          <button
            className="flex w-full items-center gap-3 text-left"
            style={{ paddingLeft: `${depth * 1.5}rem` }}
            aria-expanded={isOpen}
            title={item.name}
            onClick={() => toggleFolder(item.path)}
          >
            <ChevronRight
              size={16}
              className={`-mr-1 shrink-0 text-soft transition-transform ${isOpen ? 'rotate-90' : ''}`}
              aria-hidden="true"
            />
            {label}
          </button>
        ) : (
          // Sin flecha, pero alineada con las que la tienen.
          <div className="flex items-center gap-3" style={{ paddingLeft: tree ? `${depth * 1.5 + 1.5}rem` : 0 }}>
            {label}
          </div>
        )}
      </td>
      {showPlatform && <td className={`${cell} text-soft max-[48rem]:hidden`}>{platformName(item.platform)}</td>}
      <td className={`${cell} truncate text-sm text-soft max-lg:hidden`} title={item.path}>
        {item.path}
      </td>
      {showPlatform && (
        <td className={`${cell} text-sm text-soft max-[48rem]:hidden`}>{item.lastPlayed ? date(item.lastPlayed) : ''}</td>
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
