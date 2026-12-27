import { Minus, RefreshCw, Square, X } from 'lucide-react'
import { api } from '../lib/api'
import { useStore, type View } from '../lib/store'

const TABS: { id: View; label: string }[] = [
  { id: 'home', label: 'Inicio' },
  { id: 'library', label: 'Biblioteca' },
  { id: 'space', label: 'Liberar espacio' },
  { id: 'settings', label: 'Ajustes' }
]

const windowButton = 'grid h-full w-12 max-[42rem]:w-10 place-items-center text-soft transition-colors'

/** Barra de titulo y navegacion a la vez: la ventana no tiene marco propio. */
export default function TopBar() {
  const view = useStore((s) => s.view)
  const go = useStore((s) => s.go)
  const idle = useStore((s) => s.scan === 'idle')
  const scanned = useStore((s) => s.scannedAt !== null)
  const startScan = useStore((s) => s.startScan)
  const search = !idle ? 'Buscando…' : scanned ? 'Volver a buscar' : 'Buscar juegos'

  return (
    <header data-tauri-drag-region className="flex h-14 shrink-0 items-center border-b border-line pl-6 max-[52rem]:pl-4">
      <span data-tauri-drag-region className="pointer-events-none mr-8 flex shrink-0 items-center gap-2.5 font-bold max-[52rem]:mr-3">
        <svg viewBox="0 0 24 24" className="size-6" aria-hidden="true">
          <rect width="24" height="24" rx="6" className="fill-accent" />
          <g className="fill-on-accent">
            <rect x="5" y="6" width="14" height="3" rx="1.5" />
            <rect x="5" y="10.5" width="10" height="3" rx="1.5" opacity=".8" />
            <rect x="5" y="15" width="6" height="3" rx="1.5" opacity=".55" />
          </g>
        </svg>
        <span className="max-[52rem]:hidden">GameVault</span>
      </span>

      {/* Con el texto muy ampliado se desplaza la navegacion, nunca los botones de la ventana. */}
      <nav className="flex min-w-0 gap-1 overflow-x-auto py-1 [scrollbar-width:none] max-[42rem]:gap-0" aria-label="Secciones">
        {TABS.map(({ id, label }) => (
          <button
            key={id}
            onClick={() => go(id)}
            aria-current={view === id ? 'page' : undefined}
            className="h-9 shrink-0 rounded-lg px-3.5 font-medium whitespace-nowrap max-[42rem]:px-2.5 max-[42rem]:text-sm text-soft transition-colors hover:text-ink aria-[current]:bg-fill aria-[current]:text-ink"
          >
            {label}
          </button>
        ))}
      </nav>

      <div data-tauri-drag-region className="h-full flex-1" />

      <button
        className="btn btn-plain mr-4 shrink-0 max-[42rem]:mr-2 max-[42rem]:px-2.5"
        disabled={!idle}
        title={`${search} (F5)`}
        aria-label={search}
        onClick={startScan}
      >
        <RefreshCw size={16} className="hidden max-[42rem]:block" aria-hidden="true" />
        <span className="max-[42rem]:hidden">{search}</span>
      </button>

      <div className="flex h-full shrink-0 border-l border-line">
        <button className={`${windowButton} hover:bg-fill hover:text-ink`} aria-label="Minimizar" onClick={api.minimize}>
          <Minus size={16} />
        </button>
        <button className={`${windowButton} hover:bg-fill hover:text-ink`} aria-label="Maximizar o restaurar" onClick={api.toggleMaximize}>
          <Square size={12} />
        </button>
        <button className={`${windowButton} hover:bg-[#c42b1c] hover:text-white`} aria-label="Cerrar" onClick={api.close}>
          <X size={17} />
        </button>
      </div>
    </header>
  )
}
