import { AlertTriangle } from 'lucide-react'
import { ago, bytes, plural } from '../lib/format'
import { spareBytes, totalBytes, useStore } from '../lib/store'
import ChangeList from '../ui/ChangeList'
import Disk from '../ui/Disk'

export default function Home() {
  const { games, cleanup, changes, disks, scannedAt, errors, scan, startScan, go } = useStore()
  const withGames = new Set(games.map((g) => g.drive)).size
  const idle = scannedAt === null
  const spare = cleanup && spareBytes(cleanup, games)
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
            {games.length === 1 ? 'Tu juego ocupa' : `Tus ${games.length} juegos ocupan`} {bytes(totalBytes(games))}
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

      {/* La linea esta desde el principio: si apareciera al acabar de medir, empujaria los discos. */}
      {scannedAt !== null && spare === null && <p className="mt-1 text-soft">Midiendo lo que puedes liberar…</p>}
      {spare !== null && spare > 0 && (
        <p className="num mt-1 text-soft">
          Hay {bytes(spare)} que quizá no necesites.{' '}
          <button className="font-medium text-accent hover:underline" onClick={() => go('space')}>
            Ver qué puedes liberar
          </button>
        </p>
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

      {changes && changes.items.length > 0 && <ChangeList changes={changes} />}
    </div>
  )
}
