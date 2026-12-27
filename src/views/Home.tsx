import { AlertTriangle } from 'lucide-react'
import { ago, bytes, date, plural } from '../lib/format'
import { useStore } from '../lib/store'
import type { DetectedGame } from '../lib/types'
import Cover from '../ui/Cover'
import Disk from '../ui/Disk'
import { askUninstall } from '../ui/UninstallDialog'

const SIX_MONTHS = 182 * 24 * 60 * 60 * 1000
const MIN_SUGGESTED = 1024 ** 3

/** Juegos grandes sin abrir hace tiempo. Sin fecha no se sugiere: puede ser recien instalado. */
function forgotten(games: DetectedGame[]): DetectedGame[] {
  const limit = Date.now() - SIX_MONTHS
  return games
    .filter((g) => g.sizeBytes >= MIN_SUGGESTED && g.lastPlayed != null && g.lastPlayed < limit)
    .slice(0, 5)
}

export default function Home() {
  const { games, disks, scannedAt, errors, scan, startScan } = useStore()
  const total = games.reduce((sum, g) => sum + g.sizeBytes, 0)
  const withGames = new Set(games.map((g) => g.drive)).size
  const idle = scannedAt === null
  const suggestions = forgotten(games)
  // La nube y la red solo interesan si guardan juegos: su espacio no es el de este PC.
  const shown = disks.filter((d) =>
    d.driveType === 'fixed' || d.driveType === 'removable' || games.some((g) => g.drive === d.drive))

  return (
    <div className="page">
      {idle ? (
        <>
          <h1 className="text-4xl font-semibold tracking-tight">¿Qué juegos tienes y cuánto ocupan?</h1>
          <p className="mt-3 max-w-[60ch] text-lg text-soft">
            Busca en Steam, Epic, Xbox, EA y el resto de tus tiendas. Tarda unos segundos y no cambia nada en tu PC.
          </p>
          <button className="btn btn-primary mt-6" disabled={scan !== 'idle'} onClick={startScan}>
            Buscar juegos
          </button>
        </>
      ) : games.length > 0 ? (
        <>
          <h1 className="num text-4xl font-semibold tracking-tight">
            {games.length === 1 ? 'Tu juego ocupa' : `Tus ${games.length} juegos ocupan`} {bytes(total)}
          </h1>
          <p className="mt-2 text-soft">
            Repartidos en {plural(withGames, 'disco', 'discos')}. Última búsqueda {ago(scannedAt)}.
          </p>
        </>
      ) : (
        <>
          <h1 className="text-4xl font-semibold tracking-tight">No encontramos juegos en este PC</h1>
          <p className="mt-3 max-w-[60ch] text-lg text-soft">
            Si los tienes en una carpeta aparte, añádela en Ajustes y vuelve a buscar.
          </p>
        </>
      )}

      {errors.length > 0 && (
        <div className="mt-6 flex gap-3 rounded-xl bg-raised p-4 ring-1 ring-line">
          <AlertTriangle size={18} className="mt-0.5 shrink-0 text-warn" aria-hidden="true" />
          <div className="min-w-0">
            <p className="font-semibold">Puede faltar algo: no se pudo leer todo</p>
            <ul className="mt-1 text-sm text-soft select-text">
              {errors.map((e, i) => (
                <li key={i} className="break-words">
                  <span className="font-medium text-ink">{e.source}:</span> {e.message}
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}

      <div className="mt-12 space-y-12">
        {shown.map((disk) => (
          <Disk key={disk.drive} disk={disk} games={games.filter((g) => g.drive === disk.drive)} />
        ))}
      </div>

      {suggestions.length > 0 && (
        <section className="mt-16">
          <h2 className="text-xl font-semibold">Más de seis meses sin abrir</h2>
          <p className="mt-0.5 text-soft">
            Quitarlos liberaría {suggestions.some((g) => g.workshop) && 'hasta '}{bytes(suggestions.reduce((sum, g) => sum + g.sizeBytes, 0))}. Solo Steam guarda
            cuándo jugaste.
          </p>
          <ul className="mt-4">
            {suggestions.map((game) => (
              <li key={game.path} className="flex items-center gap-4 border-t border-line py-3">
                <Cover item={game} className="h-14 w-10" />
                <div className="min-w-0 flex-1">
                  <p className="truncate font-medium">{game.name}</p>
                  <p className="text-sm text-soft">Última vez el {date(game.lastPlayed!)}</p>
                </div>
                <span className="num font-semibold">{bytes(game.sizeBytes)}</span>
                <button className="btn btn-plain" onClick={() => askUninstall(game)}>
                  Desinstalar
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  )
}
