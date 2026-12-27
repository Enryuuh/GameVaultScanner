import { useEffect } from 'react'
import { useStore } from './lib/store'
import TopBar from './ui/TopBar'
import ScanPanel from './ui/ScanPanel'
import UninstallDialog from './ui/UninstallDialog'
import Home from './views/Home'
import Library from './views/Library'
import Settings from './views/Settings'
import Space from './views/Space'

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
    document.documentElement.dataset.theme = theme
  }, [theme])

  const Current = VIEWS[view]
  return (
    <div className="flex h-full flex-col">
      <TopBar />
      {/* `key` devuelve el scroll arriba al cambiar de vista. */}
      <main key={view} className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
        {ready && <Current />}
      </main>
      <ScanPanel />
      <UninstallDialog />
    </div>
  )
}
