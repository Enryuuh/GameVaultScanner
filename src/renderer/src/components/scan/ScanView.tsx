import { useEffect, useRef } from 'react'
import { useScanStore } from '../../store/scan-store'
import { formatElapsed } from '../../lib/format'
import CircularProgress from './CircularProgress'
import ScanLog from './ScanLog'
import PlatformCards from './PlatformCards'
import { Play, Pause, X, Zap } from 'lucide-react'

export default function ScanView() {
  const scanning = useScanStore((s) => s.scanning)
  const paused = useScanStore((s) => s.paused)
  const cancelling = useScanStore((s) => s.cancelling)
  const progress = useScanStore((s) => s.progress)
  const games = useScanStore((s) => s.games)
  const scannedAt = useScanStore((s) => s.scannedAt)
  const scanElapsed = useScanStore((s) => s.scanElapsed)
  const setScanElapsed = useScanStore((s) => s.setScanElapsed)
  const runScan = useScanStore((s) => s.runScan)
  const togglePause = useScanStore((s) => s.togglePause)
  const cancelScan = useScanStore((s) => s.cancelScan)

  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null)

  const percentage = progress
    ? Math.round((progress.current / Math.max(progress.total, 1)) * 100)
    : scanning ? 0 : (scannedAt ? 100 : 0)

  // Elapsed timer
  useEffect(() => {
    if (scanning && !paused) {
      timerRef.current = setInterval(() => {
        setScanElapsed(useScanStore.getState().scanElapsed + 1)
      }, 1000)
    }
    return () => {
      if (timerRef.current) clearInterval(timerRef.current)
    }
  }, [scanning, paused, setScanElapsed])

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="grid grid-cols-1 xl:grid-cols-3 gap-6">
        {/* Left: Progress + Controls */}
        <div className="xl:col-span-2">
          <div className="card-cyber-solid flex flex-col items-center py-8">
            <CircularProgress percentage={percentage} />

            <div className="mt-6 text-center">
              <h2 className="text-mono text-lg font-bold text-text">
                {scanning
                  ? cancelling ? 'Cancelling...' : paused ? 'Scan Paused' : 'Scan in Progress'
                  : scannedAt ? 'Scan Complete' : 'Ready to Scan'}
              </h2>
              <p className="text-[0.7rem] text-text-muted mt-1 max-w-sm">
                {scanning
                  ? cancelling
                    ? 'Stopping. Waiting for running system queries to unwind...'
                    : paused
                    ? 'Paused. Resume to continue mapping storage clusters.'
                    : 'Vault kinetic engine is mapping local storage clusters...'
                  : scannedAt
                    ? `${games.length} games detected across all volumes`
                    : 'Initiate a full system scan to detect all installed games'
                }
              </p>
            </div>

            {/* Stats */}
            {(scanning || scannedAt) && (
              <div className="flex gap-8 mt-6">
                <div className="text-center">
                  {/* Es el numero de fuentes analizadas (Steam, Epic, ...), no de archivos. */}
                  <div className="text-label">Sources</div>
                  <div className="text-mono text-sm font-bold text-text mt-1">
                    {progress ? `${progress.current} / ${progress.total}` : '--'}
                  </div>
                </div>
                <div className="text-center">
                  <div className="text-label">Elapsed</div>
                  <div className="text-mono text-sm font-bold text-text mt-1">
                    {formatElapsed(scanElapsed)}
                  </div>
                </div>
              </div>
            )}

            {/* Controls */}
            <div className="flex gap-3 mt-6">
              {!scanning ? (
                <button
                  onClick={runScan}
                  className="flex items-center gap-2 px-6 py-2.5 rounded-lg bg-accent text-bg text-mono text-xs font-bold uppercase tracking-wider hover:bg-accent-light transition-all glow-cyan cursor-pointer"
                >
                  <Zap size={16} />
                  {scannedAt ? 'Re-Scan' : 'Start Scan'}
                </button>
              ) : (
                <>
                  <button
                    onClick={togglePause}
                    disabled={cancelling}
                    className="flex items-center gap-2 px-4 py-2.5 rounded-lg border border-border text-text-secondary text-mono text-xs uppercase tracking-wider hover:border-accent hover:text-accent transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                  >
                    {paused ? <Play size={14} /> : <Pause size={14} />}
                    {paused ? 'Resume' : 'Pause'}
                  </button>
                  <button
                    onClick={cancelScan}
                    disabled={cancelling}
                    className="flex items-center gap-2 px-4 py-2.5 rounded-lg border border-red/50 text-red text-mono text-xs uppercase tracking-wider hover:bg-red/10 transition-all cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                  >
                    <X size={14} />
                    {cancelling ? 'Cancelling...' : 'Cancel Scan'}
                  </button>
                </>
              )}
            </div>
          </div>
        </div>

        {/* Right: Platform Cards */}
        <div>
          <PlatformCards />
        </div>
      </div>

      {/* Terminal Log */}
      <ScanLog />
    </div>
  )
}
