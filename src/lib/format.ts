import { platformName } from './platforms'
import type { CsvFormat, DetectedGame } from './types'

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB']

/** 64,7 GB. Un decimal como mucho, y ninguno por debajo de 1 GB o a partir de 100. */
export function bytes(n: number): string {
  let i = 0
  let value = n
  // 1000 y no 1024 como corte, para no mostrar "1.010 GB".
  while (value >= 1000 && i < UNITS.length - 1) {
    value /= 1024
    i++
  }
  const digits = i >= 3 && value < 100 ? 1 : 0
  return `${value.toLocaleString('es', { maximumFractionDigits: digits })} ${UNITS[i]}`
}

/** +4,2 GB, −3 GB. */
export const signedBytes = (n: number): string => `${n < 0 ? '−' : '+'}${bytes(Math.abs(n))}`

const conjunction = new Intl.ListFormat('es', { type: 'conjunction' })

/** «Uno, Dos y Tres», hasta seis. */
export function list(names: string[]): string {
  const shown = names.length > 6 ? [...names.slice(0, 5), plural(names.length - 5, 'juego más', 'juegos más')] : names
  return conjunction.format(shown)
}

export function plural(n: number, one: string, many: string): string {
  return `${n.toLocaleString('es')} ${n === 1 ? one : many}`
}

const relative = new Intl.RelativeTimeFormat('es', { numeric: 'auto' })

export function ago(timestamp: number): string {
  const minutes = Math.round((timestamp - Date.now()) / 60_000)
  if (minutes > -1) return 'hace un momento'
  if (minutes > -60) return relative.format(minutes, 'minute')
  const hours = Math.round(minutes / 60)
  if (hours > -24) return relative.format(hours, 'hour')
  const days = Math.round(hours / 24)
  if (days > -31) return relative.format(days, 'day')
  const months = Math.round(days / 30.4)
  return months > -12 ? relative.format(months, 'month') : relative.format(Math.round(days / 365), 'year')
}

export function date(timestamp: number): string {
  return new Date(timestamp).toLocaleDateString('es', { day: 'numeric', month: 'short', year: 'numeric' })
}

export function duration(ms: number): string {
  const s = ms / 1000
  if (s < 10) return `${s.toLocaleString('es', { maximumFractionDigits: 1 })} s`
  if (s < 60) return `${Math.round(s)} s`
  return `${Math.floor(s / 60)} min ${Math.round(s % 60)} s`
}

/** 2026-11-13, en hora local: el mismo dia que muestra la biblioteca. */
const isoDay = (timestamp: number): string => new Date(timestamp).toLocaleDateString('sv')

const KIND = { game: 'Juego', folder: 'Carpeta', file: 'Archivo' }

/** Excel solo reparte las columnas si el separador es el de la region de Windows. */
export function toCSV(items: DetectedGame[], { separator, decimal }: CsvFormat): string {
  const sep = separator === decimal ? ';' : separator
  const cell = (s: string): string => `"${s.replace(/"/g, '""')}"`
  const rows = items.map((g) =>
    [
      cell(g.name),
      cell(KIND[g.kind]),
      cell(g.kind === 'game' ? platformName(g.platform) : ''),
      cell(g.drive),
      cell(g.path),
      (g.sizeBytes / 1024 ** 3).toFixed(2).replace('.', decimal),
      cell(g.lastPlayed ? isoDay(g.lastPlayed) : '')
    ].join(sep)
  )
  // El BOM hace que Excel lea bien las tildes.
  const header = ['Nombre', 'Tipo', 'Plataforma', 'Disco', 'Ruta', 'Tamaño (GB)', 'Última vez'].join(sep)
  return '\ufeff' + [header, ...rows].join('\r\n')
}

export function toJSON(items: DetectedGame[]): string {
  return JSON.stringify(
    items.map((g) => ({
      nombre: g.name,
      tipo: KIND[g.kind],
      plataforma: g.kind === 'game' ? platformName(g.platform) : null,
      disco: g.drive,
      ruta: g.path,
      tamanoGB: +(g.sizeBytes / 1024 ** 3).toFixed(2),
      ultimaVez: g.lastPlayed ? isoDay(g.lastPlayed) : null
    })),
    null,
    2
  )
}
