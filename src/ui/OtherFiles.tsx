import { useEffect, useState } from 'react'
import { FolderOpen } from 'lucide-react'
import { api } from '../lib/api'
import { bytes } from '../lib/format'
import { useStore } from '../lib/store'

/** Las que se ven sin pedir mas. */
const FEW = 10

/** Lo que ocupa un disco sin ser un juego. Se mide al abrirlo, y otra vez tras cada busqueda. */
export default function OtherFiles({ drive, id }: { drive: string; id: string }) {
  const items = useStore((s) => s.others[drive])
  const notify = useStore((s) => s.notify)
  const measure = useStore((s) => s.measureOthers)
  const [all, setAll] = useState(false)
  const idle = useStore((s) => s.scan === 'idle')

  useEffect(() => {
    if (!items && idle) void measure(drive)
  }, [items, idle, drive, measure])

  return (
    <div id={id} className="mt-4" aria-live="polite">
      {items === 'failed' ? (
        <p className="border-t border-line py-3 text-soft">No se pudo medir. Vuelve a buscar para intentarlo de nuevo.</p>
      ) : !items || items === 'measuring' ? (
        <p className="border-t border-line py-3 text-soft">
          Recorriendo todo el disco {drive.charAt(0)}. Puede tardar un par de minutos, sobre todo en un disco duro.
        </p>
      ) : (
        <>
          <ul>
            {(items.length > FEW + 2 && !all ? items.slice(0, FEW) : items).map((item) => (
              <li key={`${item.name}-${item.path}`} className="flex min-h-13 items-center gap-4 border-t border-line py-1.5">
                <div className="min-w-0 flex-1">
                  <p className="truncate font-medium">{item.name}</p>
                  {/* La papelera no tiene una ruta que decir. */}
                  {(item.note || item.path.includes('\\')) && (
                    <p className="truncate text-sm text-soft" title={item.path || undefined}>{item.note || item.path}</p>
                  )}
                </div>
                <span className="num font-semibold whitespace-nowrap">{bytes(item.sizeBytes)}</span>
                <span className="w-9">
                  {item.path && (
                    <button
                      className="icon-btn"
                      title={`Abrir ${item.path.includes('\\') ? 'carpeta' : 'papelera'}`}
                      aria-label={`Abrir ${item.name}`}
                      onClick={() => api.openPath(item.path).catch((e) => notify(String(e), 'error'))}
                    >
                      <FolderOpen size={17} />
                    </button>
                  )}
                </span>
              </li>
            ))}
          </ul>
          {items.length > FEW + 2 && (
            <button className="btn btn-plain mt-1" aria-expanded={all} onClick={() => setAll(!all)}>
              {all ? 'Ver menos' : `Ver los ${items.length}`}
            </button>
          )}
        </>
      )}
    </div>
  )
}
