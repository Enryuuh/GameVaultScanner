import { useScanStore } from '../../store/scan-store'
import ToggleSwitch from '../ui/ToggleSwitch'
import { HardDrive, AlertTriangle } from 'lucide-react'

const THRESHOLDS = [
  { bytes: 512 * 1024 ** 2, label: '512 MB' },
  { bytes: 1024 ** 3, label: '1 GB' },
  { bytes: 5 * 1024 ** 3, label: '5 GB' },
  { bytes: 10 * 1024 ** 3, label: '10 GB' }
]

export default function HeavyScanSettings() {
  const settings = useScanStore((s) => s.settings)
  const setSettings = useScanStore((s) => s.setSettings)
  const persistSettings = useScanStore((s) => s.persistSettings)

  const update = (patch: Partial<typeof settings>): void => {
    setSettings(patch)
    persistSettings()
  }

  return (
    <div className="card-cyber-accent">
      <div className="flex items-start justify-between mb-4 gap-4">
        <div>
          <h3 className="text-mono text-sm font-bold text-text">Full Storage Analysis</h3>
          <p className="text-[0.6rem] text-text-muted mt-0.5">
            Ademas de los juegos, lista lo que mas ocupa en tus discos: carpetas y archivos
            grandes de cualquier tipo.
          </p>
        </div>
        <ToggleSwitch
          enabled={settings.includeHeavyFolders}
          onChange={(enabled) => update({ includeHeavyFolders: enabled })}
        />
      </div>

      {settings.includeHeavyFolders ? (
        <div className="space-y-3">
          <div className="flex items-start gap-2 p-3 rounded-lg bg-yellow/10 border border-yellow/30">
            <AlertTriangle size={14} className="text-yellow flex-shrink-0 mt-0.5" />
            <p className="text-[0.6rem] text-text-secondary leading-relaxed">
              Recorre los discos fijos completos, asi que el escaneo tarda bastante mas.
              Las unidades de red y extraibles se saltan. Puedes pausarlo o cancelarlo
              en cualquier momento.
            </p>
          </div>

          <div>
            <span className="text-mono text-[0.65rem] uppercase tracking-widest text-text-muted">
              Tamano minimo
            </span>
            <div className="flex flex-wrap gap-2 mt-2">
              {THRESHOLDS.map(({ bytes, label }) => (
                <button
                  key={label}
                  onClick={() => update({ heavyMinBytes: bytes })}
                  className={`px-3 py-1.5 rounded-md text-mono text-[0.7rem] uppercase tracking-wider transition-all cursor-pointer border ${
                    settings.heavyMinBytes === bytes
                      ? 'bg-accent text-bg font-bold border-accent'
                      : 'bg-card text-text-secondary border-border hover:border-accent/50 hover:text-text'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <p className="text-[0.55rem] text-text-muted leading-relaxed">
            Tras el escaneo, activa <strong className="text-text-secondary">All Storage</strong> en
            los filtros de la biblioteca para ver estas entradas junto a los juegos.
          </p>
        </div>
      ) : (
        <div className="flex items-center gap-2 text-text-muted py-2">
          <HardDrive size={14} className="opacity-50" />
          <span className="text-[0.65rem]">Desactivado: el escaneo solo busca juegos.</span>
        </div>
      )}
    </div>
  )
}
