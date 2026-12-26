import { useEffect, useState } from 'react'
import { Pause, Play, X } from 'lucide-react'
import { duration } from '../lib/format'
import { useStore } from '../lib/store'

const NOTICE_MS = 6000

/** Progreso y avisos comparten sitio: abajo a la derecha, en cualquier seccion. */
export default function ScanPanel() {
  const scanning = useStore((s) => s.scan !== 'idle')
  const notice = useStore((s) => s.notice)
  return (
    <div className="pointer-events-none fixed right-6 bottom-6 z-20 w-96" role="status" aria-live="polite">
      {scanning ? <Progress /> : notice && <NoticeCard key={notice.text} />}
    </div>
  )
}

const card = 'rise pointer-events-auto rounded-xl bg-raised shadow-[0_8px_30px_rgb(10_30_22/0.16),0_0_0_1px_var(--color-line)]'

function Progress() {
  const { scan, progress, startedAt, pausedAt, togglePause, cancel } = useStore()
  const [now, setNow] = useState(Date.now)
  const paused = scan === 'paused'
  const stopping = scan === 'cancelling'

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 500)
    return () => clearInterval(timer)
  }, [])

  const percent = Math.round((progress?.fraction ?? 0) * 100)
  const elapsed = Math.max(0, (paused ? pausedAt : now) - startedAt)
  const title = stopping ? 'Deteniendo…' : paused ? 'En pausa' : (progress?.phase ?? 'Empezando')

  return (
    <div className={`${card} p-4`}>
      <div className="flex items-baseline justify-between gap-3">
        <span className="font-semibold">{title}</span>
        <span className="num text-soft">{percent} %</span>
      </div>
      <p className="h-6 truncate text-sm text-soft" title={progress?.detail}>
        {progress?.detail}
      </p>
      <div
        className="mt-2 h-1.5 overflow-hidden rounded-full bg-sunken"
        role="progressbar"
        aria-label="Progreso de la búsqueda"
        aria-valuenow={percent}
      >
        <div
          className="h-full origin-left rounded-full bg-accent transition-transform duration-200"
          style={{ transform: `scaleX(${progress?.fraction ?? 0})` }}
        />
      </div>
      <div className="mt-3 flex items-center gap-2">
        <span className="num mr-auto text-sm text-soft">{duration(Math.floor(elapsed / 1000) * 1000)}</span>
        <button className="btn btn-plain" disabled={stopping} onClick={togglePause}>
          {paused ? <Play size={14} /> : <Pause size={14} />}
          {paused ? 'Seguir' : 'Pausar'}
        </button>
        <button className="btn btn-plain" disabled={stopping} onClick={cancel}>
          Detener
        </button>
      </div>
    </div>
  )
}

function NoticeCard() {
  const notice = useStore((s) => s.notice)!
  const dismiss = useStore((s) => s.dismiss)
  const failed = notice.tone === 'error'

  // Un error se queda hasta que alguien lo cierre.
  useEffect(() => {
    if (failed) return
    const timer = setTimeout(dismiss, NOTICE_MS)
    return () => clearTimeout(timer)
  }, [failed, dismiss])

  return (
    <div className={`${card} flex items-start gap-3 py-2 pr-2 pl-4`}>
      <p className={`flex-1 py-1.5 select-text ${failed ? 'text-danger' : ''}`}>{notice.text}</p>
      <button className="icon-btn" aria-label="Cerrar aviso" onClick={dismiss}>
        <X size={16} />
      </button>
    </div>
  )
}
