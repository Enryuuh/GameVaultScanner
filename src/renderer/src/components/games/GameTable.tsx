import type { DetectedGame, SortField } from '../../store/scan-store'
import { useScanStore, itemKind } from '../../store/scan-store'
import { formatBytesShort, formatDate } from '../../lib/format'
import PlatformBadge from './PlatformBadge'
import { MoreVertical, FolderOpen, ChevronUp, ChevronDown, Trash2, Loader2, Folder, FileText } from 'lucide-react'
import { useState } from 'react'

type UninstallStep = 'idle' | 'confirm' | 'working' | 'done'

interface GameTableProps {
  games: DetectedGame[]
  startIndex: number
}

function SortIcon({ field }: { field: SortField }) {
  const { sortField, sortDirection } = useScanStore((s) => s.filters)
  if (sortField !== field) return <ChevronDown size={10} className="opacity-0 group-hover:opacity-40" />
  return sortDirection === 'asc' ? <ChevronUp size={10} className="text-accent" /> : <ChevronDown size={10} className="text-accent" />
}

function SortHeader({ field, label, className = '' }: { field: SortField; label: string; className?: string }) {
  const toggleSort = useScanStore((s) => s.toggleSort)
  return (
    <button
      onClick={() => toggleSort(field)}
      className={`group flex items-center gap-1 text-label hover:text-accent transition-colors cursor-pointer ${className}`}
    >
      {label}
      <SortIcon field={field} />
    </button>
  )
}

export default function GameTable({ games, startIndex }: GameTableProps) {
  const [menuOpen, setMenuOpen] = useState<number | null>(null)
  const [uninstallStep, setUninstallStep] = useState<UninstallStep>('idle')
  const [uninstallMessage, setUninstallMessage] = useState<string | null>(null)

  function closeMenu(): void {
    setMenuOpen(null)
    setUninstallStep('idle')
    setUninstallMessage(null)
  }

  function openMenu(i: number): void {
    setMenuOpen(i)
    setUninstallStep('idle')
    setUninstallMessage(null)
  }

  async function handleUninstall(game: DetectedGame): Promise<void> {
    setUninstallStep('working')
    try {
      const result = await window.api.uninstallGame(game)
      setUninstallMessage(result.message)
    } catch (err) {
      setUninstallMessage(`Error: ${(err as Error).message}`)
    } finally {
      setUninstallStep('done')
    }
  }

  if (games.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center py-12 text-text-muted gap-2">
        <p className="text-mono text-xs">No entities match current filters</p>
      </div>
    )
  }

  return (
    <div className="w-full">
      {/* Header */}
      <div className="grid grid-cols-[1fr_100px_160px_80px_100px_40px] gap-2 px-3 py-2 border-b border-border">
        <SortHeader field="name" label="Name" />
        <SortHeader field="platform" label="Platform" />
        <SortHeader field="drive" label="Drive Location" />
        <SortHeader field="size" label="Size" className="justify-end" />
        <SortHeader field="installed" label="Last Played" className="justify-end" />
        <span className="text-label text-center">Actions</span>
      </div>

      {/* Rows */}
      {games.map((game, i) => (
        <div
          key={`${itemKind(game)}-${game.path}`}
          className="grid grid-cols-[1fr_100px_160px_80px_100px_40px] gap-2 px-3 py-2.5 border-b border-border/50 hover:bg-card-hover transition-colors duration-150 items-center"
        >
          {/* Game Title */}
          <div className="flex items-center gap-3 min-w-0">
            <div className={`w-8 h-8 rounded bg-card flex items-center justify-center flex-shrink-0 text-mono text-xs font-bold ${itemKind(game) === 'game' ? 'text-accent' : 'text-yellow'}`}>
              {(startIndex + i + 1).toString().padStart(2, '0')}
            </div>
            <div className="min-w-0">
              <div className="text-sm font-medium text-text truncate">{game.name}</div>
              {itemKind(game) === 'game' ? (
                <span className="badge badge-optimized text-[0.5rem]">
                  {game.sizeBytes > 50 * 1024 ** 3 ? 'OPTIMIZED' : game.sizeBytes > 10 * 1024 ** 3 ? 'READY' : 'INDEXED'}
                </span>
              ) : (
                <span className="badge badge-busy text-[0.5rem] inline-flex items-center gap-1">
                  {itemKind(game) === 'folder' ? <Folder size={8} /> : <FileText size={8} />}
                  {itemKind(game) === 'folder' ? 'FOLDER' : 'FILE'}
                </span>
              )}
            </div>
          </div>

          {/* Platform */}
          <div>
            <PlatformBadge platform={game.platform} />
          </div>

          {/* Drive Location */}
          <div className="text-mono text-[0.65rem] text-text-muted truncate" title={game.path}>
            {game.path.length > 30 ? game.drive + '\\...' + game.path.slice(-20) : game.path}
          </div>

          {/* Size */}
          <div className="text-mono text-sm font-bold text-accent text-right">
            {formatBytesShort(game.sizeBytes)}
          </div>

          {/* Last Played */}
          <div className="text-mono text-[0.65rem] text-text-muted text-right">
            {game.lastPlayed ? formatDate(game.lastPlayed) : '--'}
          </div>

          {/* Actions */}
          <div className="relative flex justify-center">
            <button
              onClick={() => (menuOpen === i ? closeMenu() : openMenu(i))}
              className="w-6 h-6 flex items-center justify-center rounded hover:bg-card transition-colors"
            >
              <MoreVertical size={14} className="text-text-muted" />
            </button>
            {menuOpen === i && (
              <div className="absolute right-0 top-7 z-10 bg-card/95 backdrop-blur-sm border border-border rounded-lg shadow-2xl shadow-black/40 py-1 min-w-[200px] animate-scale-in origin-top-right">
                <button
                  onClick={() => {
                    window.api.openPath(game.path)
                    closeMenu()
                  }}
                  className="w-full flex items-center gap-2 px-3 py-1.5 text-xs text-text-secondary hover:bg-card-hover transition-colors"
                >
                  <FolderOpen size={12} />
                  Open Folder
                </button>

                {itemKind(game) === 'game' && uninstallStep === 'idle' && (
                  <button
                    onClick={() => setUninstallStep('confirm')}
                    className="w-full flex items-center gap-2 px-3 py-1.5 text-xs text-red hover:bg-card-hover transition-colors"
                  >
                    <Trash2 size={12} />
                    Uninstall
                  </button>
                )}

                {uninstallStep === 'confirm' && (
                  <div className="px-3 py-1.5">
                    <p className="text-[0.65rem] text-text-muted mb-1.5">
                      ¿Desinstalar {game.name}?
                    </p>
                    <div className="flex gap-1.5">
                      <button
                        onClick={() => handleUninstall(game)}
                        className="flex-1 text-[0.65rem] py-1 rounded bg-red text-white hover:opacity-90 transition-opacity"
                      >
                        Confirmar
                      </button>
                      <button
                        onClick={() => setUninstallStep('idle')}
                        className="flex-1 text-[0.65rem] py-1 rounded border border-border text-text-muted hover:bg-card-hover transition-colors"
                      >
                        Cancelar
                      </button>
                    </div>
                  </div>
                )}

                {uninstallStep === 'working' && (
                  <div className="flex items-center gap-2 px-3 py-1.5 text-xs text-text-muted">
                    <Loader2 size={12} className="animate-spin" />
                    Procesando...
                  </div>
                )}

                {uninstallStep === 'done' && uninstallMessage && (
                  <div className="px-3 py-1.5">
                    <p className="text-[0.65rem] text-text-secondary leading-snug">{uninstallMessage}</p>
                    <button
                      onClick={closeMenu}
                      className="mt-1.5 text-[0.65rem] text-accent hover:underline"
                    >
                      Cerrar
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      ))}
    </div>
  )
}
