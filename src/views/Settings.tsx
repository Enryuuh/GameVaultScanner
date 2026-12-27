import { Folder, Plus, X } from 'lucide-react'
import type { ReactNode } from 'react'
import { api } from '../lib/api'
import { ago } from '../lib/format'
import { PLATFORMS } from '../lib/platforms'
import { useStore } from '../lib/store'
import type { Theme } from '../lib/types'
import Group from '../ui/Group'
import Segmented from '../ui/Segmented'

const THRESHOLDS = [
  { id: 512 * 1024 ** 2, label: '512 MB' },
  { id: 1024 ** 3, label: '1 GB' },
  { id: 5 * 1024 ** 3, label: '5 GB' },
  { id: 10 * 1024 ** 3, label: '10 GB' }
]

const THEMES: { id: Theme; label: string }[] = [
  { id: 'system', label: 'Como Windows' },
  { id: 'light', label: 'Claro' },
  { id: 'dark', label: 'Oscuro' }
]

export default function Settings() {
  const { settings, update, scannedAt, clear, notify, scan } = useStore()

  const addFolder = async (): Promise<void> => {
    try {
      const path = await api.selectFolder()
      if (!path) return
      if (settings.scanPaths.some((p) => p.toLowerCase() === path.toLowerCase())) {
        notify('Esa carpeta ya está en la lista.')
      } else {
        update({ scanPaths: [...settings.scanPaths, path] })
      }
    } catch (e) {
      notify(String(e), 'error')
    }
  }

  return (
    <div className="page">
      <h1 className="text-3xl font-semibold tracking-tight">Ajustes</h1>
      <p className="mt-1 text-soft">Los cambios en la búsqueda se notan la próxima vez que busques.</p>

      <Group title="Dónde buscar" text="Apaga las tiendas que no uses.">
        <div className="grid gap-x-10 lg:grid-cols-2">
          {PLATFORMS.map(({ id, label, hint }) => (
            <Line key={id} title={label} text={hint}>
              <Switch
                label={label}
                checked={settings.platformToggles[id] ?? true}
                onChange={(on) => update({ platformToggles: { ...settings.platformToggles, [id]: on } })}
              />
            </Line>
          ))}
        </div>
      </Group>

      <Group title="Carpetas propias" text="Cada subcarpeta cuenta como un juego. Útil para juegos portables o sin instalador.">
        {settings.scanPaths.map((path) => (
          <div key={path} className="flex items-center gap-3 border-t border-line py-2">
            <Folder size={18} className="shrink-0 text-soft" aria-hidden="true" />
            <span className="min-w-0 flex-1 truncate" title={path}>{path}</span>
            <button
              className="icon-btn"
              aria-label={`Quitar ${path}`}
              onClick={() => update({ scanPaths: settings.scanPaths.filter((p) => p !== path) })}
            >
              <X size={17} />
            </button>
          </div>
        ))}
        <div className="border-t border-line pt-4">
          <button className="btn btn-plain" onClick={addFolder}>
            <Plus size={16} /> Añadir carpeta
          </button>
        </div>
      </Group>

      <Group
        title="Análisis completo"
        text="Lista las carpetas y archivos que más ocupan, sean o no juegos. Hazlo cuando quieras desde Biblioteca."
      >
        <Line
          title="Hacerlo en cada búsqueda"
          text="Tarda más, sobre todo en discos mecánicos. No recorre unidades de red, extraíbles ni en la nube."
        >
          <Switch
            label="Hacerlo en cada búsqueda"
            checked={settings.includeHeavyFolders}
            onChange={(includeHeavyFolders) => update({ includeHeavyFolders })}
          />
        </Line>
        <Line title="Mostrar a partir de">
          <Segmented
            label="Tamaño mínimo"
            value={settings.heavyMinBytes}
            options={THRESHOLDS}
            onChange={(heavyMinBytes) => update({ heavyMinBytes })}
          />
        </Line>
      </Group>

      <Group title="Internet" text="La app funciona sin conexión. Esto es lo único que consulta fuera de tu PC.">
        <Line
          title="Mirar qué juegos necesitan SSD"
          text="Lo busca en la tienda de Steam para sugerirte en qué disco va mejor cada uno. Solo envía el número o el nombre del juego."
        >
          <Switch
            label="Mirar qué juegos necesitan SSD"
            checked={settings.checkRequirements}
            onChange={(checkRequirements) => update({ checkRequirements })}
          />
        </Line>
      </Group>

      <Group title="Aplicación">
        <Line title="Apariencia">
          <Segmented label="Apariencia" value={settings.theme} options={THEMES} onChange={(theme) => update({ theme })} />
        </Line>
        <Line
          title="Último resultado"
          text={scannedAt ? `Guardado ${ago(scannedAt)} para no tener que buscar cada vez.` : 'No hay nada guardado.'}
        >
          <button className="btn btn-plain" disabled={scannedAt === null || scan !== 'idle'} onClick={clear}>
            Borrar
          </button>
        </Line>
        <Line title="Versión">
          <span className="num text-soft">{__APP_VERSION__}</span>
        </Line>
      </Group>
    </div>
  )
}

function Line({ title, text, children }: { title: string; text?: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-6 border-t border-line py-3">
      <div className="min-w-0 flex-1">
        <p className="font-medium">{title}</p>
        {text && <p className="text-sm text-soft">{text}</p>}
      </div>
      {children}
    </div>
  )
}

function Switch({ label, checked, onChange }: { label: string; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className="group relative h-6 w-11 shrink-0 rounded-full bg-other transition-colors aria-checked:bg-accent"
    >
      <span className="absolute top-0.5 left-0.5 size-5 rounded-full bg-white shadow transition-[translate,background-color] duration-150 group-aria-checked:translate-x-5 group-aria-checked:bg-on-accent" />
    </button>
  )
}
