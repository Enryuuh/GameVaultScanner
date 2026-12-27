import { useEffect, useRef, useState, type ReactNode } from 'react'
import { AlertTriangle, ChevronDown } from 'lucide-react'
import { bytes, plural } from '../lib/format'
import { useStore } from '../lib/store'
import type { DetectedGame, DiskInfo } from '../lib/types'
import { api } from '../lib/api'
import OtherFiles from './OtherFiles'

/** Por debajo de esta parte del estante una portada seria una raya: se agrupan. */
const MIN_SHARE = 0.014

const FALLBACK_LABEL: Record<DiskInfo['driveType'], string> = {
  fixed: 'Disco local',
  removable: 'Extraíble',
  network: 'Unidad de red',
  virtual: 'Unidad virtual',
  other: 'Unidad'
}

/** «Juegos, SSD». Sin nombre propio basta con el tipo. */
function describe({ label, media, driveType }: DiskInfo): string {
  if (!media) return label || FALLBACK_LABEL[driveType]
  if (label) return `${label}, ${media === 'ssd' ? 'SSD' : 'disco duro'}`
  return media === 'ssd' ? 'SSD' : 'Disco duro'
}

export default function Disk({ disk, games }: { disk: DiskInfo; games: DetectedGame[] }) {
  const gamesBytes = Math.min(games.reduce((sum, g) => sum + g.sizeBytes, 0), disk.usedBytes)
  const otherBytes = disk.usedBytes - gamesBytes
  const share = (n: number): number => (n / disk.totalBytes) * 100
  const [open, setOpen] = useState(false)
  const busy = useStore((s) => s.scan !== 'idle')
  const panel = `otros-${disk.drive.charAt(0)}`
  const nearlyFull = disk.driveType === 'fixed' && disk.freeBytes < disk.totalBytes * 0.1

  return (
    <section aria-label={`Disco ${disk.drive}`}>
      <div className="mb-2.5 flex items-baseline gap-2.5">
        <h2 className="text-xl font-semibold">{disk.drive}</h2>
        <span className="text-soft">{describe(disk)}</span>
        <span className={`num ml-auto flex items-center gap-1.5 ${nearlyFull ? 'font-semibold text-warn' : ''}`}>
          {nearlyFull && <AlertTriangle size={15} aria-hidden="true" />}
          {nearlyFull ? 'Casi lleno, quedan ' : 'Quedan '}
          {bytes(disk.freeBytes)} de {bytes(disk.totalBytes)}
        </span>
      </div>

      <div className="flex h-2.5 gap-0.5 overflow-hidden rounded-[4px] bg-free forced-color-adjust-none">
        {gamesBytes > 0 && <div className="min-w-1 bg-accent" style={{ width: `${share(gamesBytes)}%` }} />}
        <div className="bg-other" style={{ width: `${share(otherBytes)}%` }} />
      </div>

      {games.length > 0 && gamesBytes > 0 && (
        <>
          {/* El tramo de juegos de la barra, ampliado hasta ocupar todo el estante. */}
          <div
            aria-hidden="true"
            className="h-4 bg-accent/20"
            style={{ clipPath: `polygon(0 0, ${share(gamesBytes)}% 0, 100% 100%, 0 100%)` }}
          />
          <Shelf games={games} />
        </>
      )}

      <dl className="num mt-3 flex flex-wrap gap-x-6 gap-y-1 text-sm text-soft">
        {games.length > 0 && (
          <Key color="bg-accent" label={plural(games.length, 'juego', 'juegos')} value={bytes(gamesBytes)} />
        )}
        <Key color="bg-other" label={games.length > 0 ? 'Otros archivos' : 'Ocupado'} value={bytes(otherBytes)}>
          {/* Recorrer la red o la nube tardaria horas. */}
          {disk.driveType === 'fixed' && (
            <button
              className="flex items-center gap-0.5 font-medium text-accent hover:underline disabled:text-soft disabled:no-underline"
              aria-expanded={open}
              aria-controls={panel}
              aria-label={`${open ? 'Ocultar' : 'Ver'} qué ocupa el disco ${disk.drive.charAt(0)} además de los juegos`}
              disabled={busy && !open}
              onClick={() => setOpen(!open)}
            >
              {open ? 'Ocultar' : 'Ver qué son'}
              <ChevronDown size={15} className={`transition-transform ${open ? 'rotate-180' : ''}`} aria-hidden="true" />
            </button>
          )}
        </Key>
        <Key color="bg-free" label="Libre" value={bytes(disk.freeBytes)} />
      </dl>
      {open && <OtherFiles drive={disk.drive} id={panel} />}
    </section>
  )
}

function Key({ color, label, value, children }: { color: string; label: string; value: string; children?: ReactNode }) {
  return (
    <div className="flex items-center gap-2">
      <span className={`size-2.5 rounded-[3px] forced-color-adjust-none ${color}`} aria-hidden="true" />
      <dt>{label}</dt>
      <dd className="flex items-center gap-2 font-medium text-ink">
        {value}
        {children}
      </dd>
    </div>
  )
}

/** Las portadas de los juegos del disco, cada una tan ancha como lo que ocupa. */
function Shelf({ games }: { games: DetectedGame[] }) {
  const showGame = useStore((s) => s.showGame)
  const { go, setTab, setFilter } = useStore.getState()
  const shelf = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(0)
  const [hover, setHover] = useState<{ name: string; size: number; x: number } | null>(null)

  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width))
    observer.observe(shelf.current!)
    return () => observer.disconnect()
  }, [])

  // Llegan ordenados de mayor a menor.
  const total = games.reduce((sum, g) => sum + g.sizeBytes, 0)
  const big = games.filter((g) => g.sizeBytes >= total * MIN_SHARE)
  const rest = games.slice(big.length)
  const restBytes = rest.reduce((sum, g) => sum + g.sizeBytes, 0)

  const track = (name: string, size: number) => {
    const show = (e: { currentTarget: HTMLElement }): void => {
      const tile = e.currentTarget
      setHover({ name, size, x: ((tile.offsetLeft + tile.offsetWidth / 2) / tile.parentElement!.offsetWidth) * 100 })
    }
    return { onMouseEnter: show, onFocus: show, onMouseLeave: () => setHover(null), onBlur: () => setHover(null) }
  }

  return (
    <div className="relative">
      <div ref={shelf} className="relative flex h-32 gap-0.5">
        {big.map((game) => (
          <button
            key={game.path}
            onClick={() => showGame(game)}
            aria-label={`${game.name}, ${bytes(game.sizeBytes)}`}
            className="group relative min-w-3 overflow-hidden rounded-[4px] focus-visible:z-10"
            style={{ flex: `${game.sizeBytes} 1 0` }}
            {...track(game.name, game.sizeBytes)}
          >
            <Tile game={game} width={(game.sizeBytes / total) * width} />
            <span className="absolute inset-0 ring-accent transition-shadow ring-inset group-hover:ring-3" />
          </button>
        ))}
        {rest.length > 0 && (
          <button
            onClick={() => {
              setTab('games')
              setFilter({ drive: games[0].drive })
              go('library')
            }}
            className="num min-w-16 rounded-[4px] bg-fill px-2 text-sm leading-tight font-medium text-soft transition-colors hover:text-ink"
            style={{ flex: `${restBytes} 1 0` }}
            {...track(`Otros ${plural(rest.length, 'juego', 'juegos')}`, restBytes)}
          >
            {rest.length} más
          </button>
        )}
      </div>
      {hover && (
        <div
          role="presentation"
          className="pointer-events-none absolute bottom-full z-10 mb-1.5 rounded-lg bg-ink px-2.5 py-1 text-sm whitespace-nowrap text-bg"
          // Se desplaza segun su posicion para no salirse por los lados.
          style={{ left: `${hover.x}%`, transform: `translateX(-${hover.x}%)` }}
        >
          <span className="font-semibold">{hover.name}</span> <span className="num opacity-80">{bytes(hover.size)}</span>
        </div>
      )}
    </div>
  )
}

const TILE_HEIGHT = 128
/** Mas estrecho, un logo entero seria un punto. */
const MIN_LOGO = 28

/** La imagen que mejor encaja en el hueco. Sin imagen, el nombre: de pie, como en un lomo, si no cabe. */
function Tile({ game, width }: { game: DetectedGame; width: number }) {
  const [failed, setFailed] = useState(false)
  const hero = width > TILE_HEIGHT * 1.1 && game.hero
  const image = hero || game.cover

  // Fuera de Steam son logos cuadrados: enteros y sin estirar, salvo que el hueco sea una franja.
  const logo = game.platform !== 'steam'
  if (image && logo && width >= MIN_LOGO && !failed) {
    return (
      <span className="flex size-full flex-col items-center justify-center gap-2 overflow-hidden bg-accent/20 p-1">
        <img
          src={api.imageUrl(image)}
          alt=""
          decoding="async"
          draggable={false}
          onError={() => setFailed(true)}
          className={`max-h-18 min-h-0 max-w-full rounded-md object-contain ${image.endsWith('.ico') ? '' : 'bg-logo'}`}
        />
        {width >= 90 && <span className="max-w-full truncate px-1 text-sm font-semibold">{game.name}</span>}
      </span>
    )
  }
  if (image && !failed) {
    return (
      <>
        <img
          src={api.imageUrl(image)}
          alt=""
          decoding="async"
          draggable={false}
          onError={() => setFailed(true)}
          className={`size-full object-cover ${logo ? 'bg-logo' : 'bg-fill object-[50%_30%]'}`}
        />
        {hero && (
          <span className="absolute inset-x-0 bottom-0 truncate bg-linear-to-t from-black/75 to-transparent px-3 pt-8 pb-2 text-left font-semibold text-white">
            {game.name}
          </span>
        )}
      </>
    )
  }
  return (
    <span className="flex size-full items-end overflow-hidden bg-accent/20 p-2 text-left text-sm leading-tight font-semibold">
      {width >= 90 ? (
        <span className="line-clamp-3">{game.name}</span>
      ) : (
        width >= 28 && <span className="max-h-full rotate-180 truncate [writing-mode:vertical-rl]">{game.name}</span>
      )}
    </span>
  )
}
