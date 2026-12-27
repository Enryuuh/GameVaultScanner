import { bytes, list } from '../lib/format'
import { platformName } from '../lib/platforms'
import { useStore } from '../lib/store'
import type { DetectedGame, Move, Platform } from '../lib/types'
import Cover from './Cover'
import Group from './Group'

/** Donde esta la opcion en cada tienda que la tiene. */
const HOW: Partial<Record<Platform, string>> = {
  steam: 'En Steam: clic derecho en el juego, Propiedades, Archivos instalados, y ahí la opción de mover la instalación.',
  xbox: 'En la app Xbox: en los tres puntos del juego, Administrar, Archivos, y ahí la opción de cambiar de unidad.'
}

function reason({ need, to }: Move, from: string): string {
  const letter = from.charAt(0)
  if (!to) return `Necesita SSD y está en ${letter}, un disco duro. No cabe en ningún SSD.`
  if (need === 'any') return `No pide SSD. En ${to.charAt(0)} deja sitio en ${letter}, que es SSD y se está quedando sin espacio.`
  return need === 'ssd'
    ? `Necesita SSD y está en ${letter}, un disco duro. Cabe en ${to.charAt(0)}.`
    : `Va mejor en un SSD y está en ${letter}, un disco duro. Cabe en ${to.charAt(0)}.`
}

/** Solo tiene sentido con un SSD y un disco duro. */
export default function Moves() {
  const { disks, games, moves, settings, update, loadMoves } = useStore()
  const has = (media: string): boolean => disks.some((d) => d.driveType === 'fixed' && d.media === media)
  if (!has('ssd') || !has('hdd')) return null

  const title = 'Cada juego en su disco'
  if (!settings.checkRequirements) {
    return (
      <Group
        title={title}
        text="Algunos juegos necesitan un SSD y otros no lo piden."
      >
        <div className="border-t border-line pt-3">
          <p className="max-w-[62ch]">
            La app puede mirar en la tienda de Steam qué pide cada uno y decirte cuáles conviene mover. Solo envía el
            número o el nombre del juego, y puedes apagarlo en Ajustes.
          </p>
          <button className="btn btn-plain mt-3" onClick={() => update({ checkRequirements: true })}>
            Consultar en Steam
          </button>
        </div>
      </Group>
    )
  }
  if (!moves) {
    return (
      <Group title={title}>
        <p className="border-t border-line py-3 text-soft">Mirando qué necesita cada juego…</p>
      </Group>
    )
  }

  const rows = moves.moves.flatMap((move) => {
    const game = games.find((g) => g.path === move.path)
    return game ? [{ move, game }] : []
  })
  const stores = [...new Set(rows.filter((r) => r.move.to).map((r) => r.game.platform))]
  const how = stores.map((p) => HOW[p] ?? `En ${platformName(p)}: si no ofrece mover el juego, instálalo de nuevo en el otro disco.`)

  return (
    <Group title={title} text="Según los requisitos que publica Steam y el sitio que queda en cada disco.">
      {rows.map(({ move, game }) => <Row key={game.path} move={move} game={game} />)}
      <div className="space-y-2 border-t border-line py-3 text-sm text-soft">
        {rows.length === 0 && !moves.error && <p className="text-base text-ink">No hace falta mover ninguno.</p>}
        {how.map((text) => <p key={text}>{text}</p>)}
        {moves.unknown.length > 0 && (
          <p>
            No hay datos de {list(moves.unknown)}, así que no se {moves.unknown.length === 1 ? 'sugiere moverlo' : 'sugiere moverlos'}.
          </p>
        )}
        {moves.error && (
          <p className="text-ink">
            {moves.error}{' '}
            <button className="font-medium text-accent hover:underline" onClick={() => void loadMoves()}>
              Volver a intentarlo
            </button>
          </p>
        )}
      </div>
    </Group>
  )
}

function Row({ move, game }: { move: Move; game: DetectedGame }) {
  return (
    <div className="flex items-center gap-4 border-t border-line py-3">
      <Cover item={game} className="h-14 w-10" />
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium">{game.name}</p>
        <p className="text-sm text-soft">{reason(move, game.drive)}</p>
      </div>
      <span className="num font-semibold whitespace-nowrap">{bytes(game.sizeBytes)}</span>
      <span className="num w-32 text-center font-medium whitespace-nowrap">
        {move.to ? `De ${game.drive.charAt(0)} a ${move.to.charAt(0)}` : ''}
      </span>
    </div>
  )
}
