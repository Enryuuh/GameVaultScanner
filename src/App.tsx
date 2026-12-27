import { useEffect, useLayoutEffect, useRef } from 'react'
import { useStore, type View } from './lib/store'
import TopBar from './ui/TopBar'
import ScanPanel from './ui/ScanPanel'
import UninstallDialog from './ui/UninstallDialog'
import Home from './views/Home'
import Library from './views/Library'
import Settings from './views/Settings'
import Space from './views/Space'

/** Donde se quedo cada seccion. Buscar un juego concreto o filtrar empieza arriba. */
const scrolled: Partial<Record<View, number>> = {}
useStore.subscribe((s, before) => {
  if (s.filters !== before.filters || s.tab !== before.tab || s.sort !== before.sort) delete scrolled.library
})

function shortcut(e: KeyboardEvent): void {
  if (document.querySelector('dialog[open]')) return
  const { go, startScan } = useStore.getState()
  const key = e.key.toLowerCase()
  if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'f') {
    e.preventDefault()
    go('library')
    // La biblioteca puede no estar aun en pantalla.
    requestAnimationFrame(() => document.querySelector<HTMLInputElement>('input[type=search]')?.select())
  } else if (key === 'f5' || (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'r')) {
    e.preventDefault()
    if (!e.repeat) void startScan()
  }
}

const VIEWS = { home: Home, library: Library, space: Space, settings: Settings }

export default function App() {
  const view = useStore((s) => s.view)
  const ready = useStore((s) => s.ready)
  const theme = useStore((s) => s.settings.theme)
  const init = useStore((s) => s.init)
  const refresh = useStore((s) => s.refresh)

  useEffect(() => {
    void init()
  }, [init])

  // Al volver de Steam u otro desinstalador, lo que se haya quitado desaparece de la lista.
  useEffect(() => {
    const onFocus = (): void => void refresh()
    window.addEventListener('focus', onFocus)
    return () => window.removeEventListener('focus', onFocus)
  }, [refresh])

  useEffect(() => {
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [])

  const main = useRef<HTMLElement>(null)
  useLayoutEffect(() => {
    main.current?.scrollTo({ top: scrolled[view] ?? 0, behavior: 'instant' })
  }, [view, ready])

  useEffect(() => {
    document.documentElement.dataset.theme = theme
  }, [theme])

  const Current = VIEWS[view]
  return (
    <div className="flex h-full flex-col">
      <TopBar />
      <main
        ref={main}
        key={view}
        onScroll={(e) => (scrolled[view] = e.currentTarget.scrollTop)}
        className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]"
      >
        {ready && <Current />}
      </main>
      <ScanPanel />
      <UninstallDialog />
    </div>
  )
}
