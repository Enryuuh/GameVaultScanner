import { LayoutDashboard, Gamepad2, Radar, Settings, Zap, X, Pause, Play } from 'lucide-react'
import { useScanStore } from '../../store/scan-store'
import type { View } from '../../store/scan-store'

const NAV_ITEMS: { id: View; label: string; icon: typeof LayoutDashboard }[] = [
  { id: 'dashboard', label: 'Dashboard', icon: LayoutDashboard },
  { id: 'games', label: 'Games', icon: Gamepad2 },
  { id: 'scan', label: 'Scan', icon: Radar },
  { id: 'settings', label: 'Settings', icon: Settings }
]

export default function Sidebar() {
  const view = useScanStore((s) => s.view)
  const setView = useScanStore((s) => s.setView)
  const games = useScanStore((s) => s.games)
  const scannedAt = useScanStore((s) => s.scannedAt)
  const scanning = useScanStore((s) => s.scanning)
  const paused = useScanStore((s) => s.paused)
  const cancelling = useScanStore((s) => s.cancelling)
  const progress = useScanStore((s) => s.progress)
  const runScan = useScanStore((s) => s.runScan)
  const togglePause = useScanStore((s) => s.togglePause)
  const cancelScan = useScanStore((s) => s.cancelScan)

  const percentage = progress
    ? Math.round((progress.current / Math.max(progress.total, 1)) * 100)
    : 0

  return (
    <div className="w-52 bg-surface border-r border-border flex flex-col">
      {/* Logo */}
      <div className="px-4 py-5 border-b border-border">
        <div className="flex items-center gap-2">
          <Zap size={18} className="text-accent drop-shadow-[0_0_6px_var(--color-accent-glow)]" />
          <div>
            <div className="text-mono text-xs font-bold text-accent tracking-wider">GAMEVAULT</div>
            <div className="text-mono text-[0.55rem] text-text-muted tracking-widest uppercase">Kinetic Scanner</div>
          </div>
        </div>
      </div>

      {/* Navigation */}
      <nav className="flex-1 p-3 space-y-1">
        {NAV_ITEMS.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            onClick={() => setView(id)}
            className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-mono text-xs tracking-wider uppercase transition-all duration-200 ease-out ${
              view === id
                ? 'bg-accent-dim text-accent border-l-2 border-accent shadow-[0_0_16px_-4px_var(--color-accent-glow)]'
                : 'text-text-muted border-l-2 border-transparent hover:bg-card-hover hover:text-text-secondary hover:translate-x-0.5'
            }`}
          >
            <Icon size={16} />
            {label}
          </button>
        ))}
      </nav>

      {/* Scan control: siempre visible, en cualquier vista */}
      <div className="px-3 pb-3">
        {!scanning ? (
          <button
            onClick={runScan}
            className="w-full flex items-center justify-center gap-2 px-3 py-2.5 rounded-lg bg-accent text-bg text-mono text-[0.7rem] font-bold uppercase tracking-wider hover:bg-accent-light transition-all glow-cyan cursor-pointer"
          >
            <Zap size={14} />
            {scannedAt ? 'Re-Scan' : 'Scan Now'}
          </button>
        ) : (
          <div className="space-y-2">
            <div className="text-mono text-[0.6rem] text-text-secondary text-center">
              {cancelling ? 'Stopping...' : paused ? 'Paused' : 'Scanning'} · {percentage}%
            </div>
            <div className="w-full h-1.5 bg-bg rounded overflow-hidden">
              <div
                className={`h-full transition-all duration-300 ${cancelling ? 'bg-red' : paused ? 'bg-yellow' : 'bg-accent'}`}
                style={{ width: `${percentage}%` }}
              />
            </div>
            <div className="flex gap-2">
              <button
                onClick={togglePause}
                disabled={cancelling}
                className="flex-1 flex items-center justify-center gap-1 px-2 py-1.5 rounded-md border border-border text-text-secondary text-mono text-[0.6rem] uppercase tracking-wider hover:border-accent hover:text-accent transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
              >
                {paused ? <Play size={11} /> : <Pause size={11} />}
                {paused ? 'Resume' : 'Pause'}
              </button>
              <button
                onClick={cancelScan}
                disabled={cancelling}
                className="flex-1 flex items-center justify-center gap-1 px-2 py-1.5 rounded-md border border-red/50 text-red text-mono text-[0.6rem] uppercase tracking-wider hover:bg-red/10 transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
              >
                <X size={11} />
                {cancelling ? 'Stopping' : 'Stop'}
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="p-3 border-t border-border">
        {scannedAt && (
          <div className="text-mono text-[0.6rem] text-text-muted text-center">
            {games.length} games indexed
          </div>
        )}
        <div className="text-mono text-[0.5rem] text-text-muted text-center mt-2 opacity-50">
          v{__APP_VERSION__}
        </div>
      </div>
    </div>
  )
}
