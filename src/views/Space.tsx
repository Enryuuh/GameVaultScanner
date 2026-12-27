import type { ReactNode } from 'react'
import { api } from '../lib/api'
import { bytes, date } from '../lib/format'
import { platformName } from '../lib/platforms'
import { copies, forgotten, spareBytes, totalBytes, useStore } from '../lib/store'
import type { CleanupItem, DetectedGame } from '../lib/types'
import Cover from '../ui/Cover'
import Empty from '../ui/Empty'
import Group from '../ui/Group'
import Moves from '../ui/Moves'
import { askUninstall } from '../ui/UninstallDialog'

export default function Space() {
  const { games, cleanup, scannedAt, scan, startScan } = useStore()

  if (scannedAt === null) {
    return (
      <Empty title="Aún no has buscado tus juegos" text="Con la primera búsqueda verás aquí lo que quizá te sobra.">
        <button className="btn btn-primary" disabled={scan !== 'idle'} onClick={startScan}>
          Buscar juegos
        </button>
      </Empty>
    )
  }

  // Todo a la vez: si los restos llegaran despues, moverian los botones de desinstalar.
  if (cleanup === null) {
    return (
      <div className="page">
        <h1 className="text-3xl font-semibold tracking-tight">Liberar espacio</h1>
        <p className="mt-1 text-soft">Midiendo restos y cachés…</p>
      </div>
    )
  }

  const leftovers = cleanup.filter((c) => c.kind === 'leftover')
  const caches = cleanup.filter((c) => c.kind !== 'leftover')
  const unused = forgotten(games)
  const twins = copies(games)
  const repeated = games.filter((g) => twins.has(g.path)).sort((a, b) => a.name.localeCompare(b.name, 'es'))
  const total = spareBytes(cleanup, games)

  return (
    <div className="page">
      <h1 className="text-3xl font-semibold tracking-tight">Liberar espacio</h1>
      <p className="num mt-1 text-soft">
        {total > 0
          ? `Hasta ${bytes(total)}. La app no borra carpetas: las abre para que decidas tú.`
          : 'No hay nada que liberar: ni restos, ni cachés grandes, ni juegos repetidos u olvidados.'}
      </p>

      {repeated.length > 0 && (
        <Group title="Instalados dos veces" text="El mismo juego en dos tiendas. Quédate con el que uses: las partidas no siempre se comparten.">
          {repeated.map((game) => (
            <Game key={game.path} game={game} text={`En ${platformName(game.platform)}, disco ${game.drive.charAt(0)}`} />
          ))}
        </Group>
      )}

      {leftovers.length > 0 && (
        <Group
          title="Restos de juegos"
          text={`${bytes(totalBytes(leftovers))} en carpetas de juegos que su tienda ya no tiene instalados. Pueden guardar partidas, mods o mapas tuyos: míralas antes de borrar.`}
        >
          {leftovers.map((item) => <Folder key={item.path} item={item} text={`${item.platform ? `${platformName(item.platform)}, en` : 'En'} ${item.path.slice(0, item.path.lastIndexOf('\\'))}`} />)}
        </Group>
      )}

      {caches.length > 0 && (
        <Group
          title="Cachés y temporales"
          text={`${bytes(totalBytes(caches))} en archivos de paso que se acumulan. Con el tiempo vuelven a ocupar algo.`}
        >
          {caches.map((item) => <Folder key={item.path} item={item} text={item.note} />)}
        </Group>
      )}

      {/* Antes de los olvidados, que pueden ser muchos y lo dejarian escondido. */}
      <Moves />

      {unused.length > 0 && (
        <Group
          title="Más de seis meses sin abrir"
          text={`${bytes(totalBytes(unused))} en juegos de Steam o Epic. Las demás tiendas no guardan cuándo jugaste.`}
        >
          {unused.map((game) => (
            <Game key={game.path} game={game} text={`Última vez el ${date(game.lastPlayed!)}`} />
          ))}
        </Group>
      )}
    </div>
  )
}

function Game({ game, text }: { game: DetectedGame; text: string }) {
  return (
    <Row icon={<Cover item={game} className="h-14 w-10" />} name={game.name} text={text} size={game.sizeBytes}>
      <button
        className="btn btn-plain w-32"
        aria-label={`Desinstalar ${game.name} de ${platformName(game.platform)}`}
        onClick={() => askUninstall(game)}
      >
        Desinstalar
      </button>
    </Row>
  )
}

function Folder({ item, text }: { item: CleanupItem; text: string }) {
  const notify = useStore((s) => s.notify)
  const trash = item.kind === 'trash'
  return (
    <Row name={item.name} text={text} title={trash ? undefined : item.path} size={item.sizeBytes}>
      <button
        className="btn btn-plain w-32"
        aria-label={trash ? 'Abrir la papelera de reciclaje' : `Abrir la carpeta de ${item.name}`}
        onClick={() => api.openPath(item.path).catch((e) => notify(String(e), 'error'))}
      >
        {trash ? 'Abrir papelera' : 'Abrir carpeta'}
      </button>
    </Row>
  )
}

function Row({ icon, name, text, title, size, children }: {
  icon?: ReactNode
  name: string
  text: string
  title?: string
  size: number
  children: ReactNode
}) {
  return (
    <div className="flex items-center gap-4 border-t border-line py-3">
      {icon}
      <div className="min-w-0 flex-1" title={title}>
        <p className="truncate font-medium">{name}</p>
        <p className="line-clamp-2 text-sm wrap-anywhere text-soft">{text}</p>
      </div>
      <span className="num font-semibold whitespace-nowrap">{bytes(size)}</span>
      {children}
    </div>
  )
}
