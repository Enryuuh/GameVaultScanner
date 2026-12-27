import { useEffect, useRef, useState } from 'react'
import { create } from 'zustand'
import { api } from '../lib/api'
import { bytes } from '../lib/format'
import { uninstallNotice } from '../lib/platforms'
import { useStore } from '../lib/store'
import type { DetectedGame } from '../lib/types'

const useTarget = create<{ game: DetectedGame | null }>(() => ({ game: null }))

export const askUninstall = (game: DetectedGame): void => useTarget.setState({ game })

export default function UninstallDialog() {
  const game = useTarget((s) => s.game)
  const notify = useStore((s) => s.notify)
  const refresh = useStore((s) => s.refresh)
  const ref = useRef<HTMLDialogElement>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (game) ref.current?.showModal()
    else ref.current?.close()
  }, [game])

  const close = (): void => useTarget.setState({ game: null })

  const confirm = async (): Promise<void> => {
    if (!game) return
    setBusy(true)
    try {
      const result = await api.uninstallGame(game)
      notify(result.message, result.ok ? 'ok' : 'error')
      await refresh()
    } catch (e) {
      notify(String(e), 'error')
    } finally {
      setBusy(false)
      close()
    }
  }

  return (
    <dialog
      ref={ref}
      onClose={close}
      aria-labelledby="uninstall-title"
      className="m-auto w-[26rem] floating rounded-2xl p-6 text-ink"
    >
      {game && (
        <>
          <h2 id="uninstall-title" className="text-xl leading-snug font-semibold text-balance">
            ¿Desinstalar {game.name}?
          </h2>
          <p className="mt-2 text-soft">
            Ocupa {bytes(game.sizeBytes)} en el disco {game.drive.charAt(0)}. {uninstallNotice(game)}
          </p>
          {game.workshop && (
            <p className="mt-2 text-soft">
              De ellos, {bytes(game.workshop.sizeBytes)} son de Workshop y Steam puede dejarlos en el disco. Si quedan,
              los verás en Liberar espacio al volver a buscar.
            </p>
          )}
          <div className="mt-6 flex justify-end gap-3">
            <button className="btn btn-plain" autoFocus onClick={close}>
              Cancelar
            </button>
            <button className="btn btn-danger" disabled={busy} onClick={confirm}>
              {busy ? 'Desinstalando…' : 'Desinstalar'}
            </button>
          </div>
        </>
      )}
    </dialog>
  )
}
