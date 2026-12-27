import { useState } from 'react'
import { ago, signedBytes } from '../lib/format'
import { platformName } from '../lib/platforms'
import type { Change, Changes } from '../lib/types'
import Group from './Group'

/** Las que se ven sin pedir mas. */
const FEW = 5

function describe({ kind, name, drive, platform }: Change): { name: string; text: string } {
  const letter = drive.charAt(0)
  const where = `${platform ? `${platformName(platform)}, disco` : 'disco'} ${letter}`
  switch (kind) {
    case 'new': return { name, text: `Nuevo. ${where}` }
    case 'removed': return { name, text: `Ya no está. ${where}` }
    case 'grown': return { name, text: `Ha crecido. ${where}` }
    case 'shrunk': return { name, text: `Ocupa menos. ${where}` }
    case 'other': return { name: `Otros archivos del disco ${letter}`, text: 'Lo que no son juegos' }
  }
}

export default function ChangeList({ changes }: { changes: Changes }) {
  const [all, setAll] = useState(false)
  const { items, since } = changes
  // Un boton para ensenar una o dos filas mas sobra.
  const long = items.length > FEW + 2
  return (
    <Group title="Qué ha cambiado" text={`Desde la búsqueda de ${ago(since).replace(/^hace un momento$/, 'hace un rato')}.`}>
      <ul>
        {(long && !all ? items.slice(0, FEW) : items).map((change) => {
          const { name, text } = describe(change)
          return (
            <li key={`${change.kind}-${change.drive}-${change.path}`} className="flex items-center gap-4 border-t border-line py-2.5">
              <div className="min-w-0 flex-1" title={change.path || undefined}>
                <p className="truncate font-medium">{name}</p>
                <p className="truncate text-sm text-soft">{text}</p>
              </div>
              <span className="num font-semibold whitespace-nowrap">{signedBytes(change.bytes)}</span>
            </li>
          )
        })}
      </ul>
      {long && (
        <button className="btn btn-plain mt-2" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? 'Ver menos' : `Ver los ${items.length}`}
        </button>
      )}
    </Group>
  )
}
