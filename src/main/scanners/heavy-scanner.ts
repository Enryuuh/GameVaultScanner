import { readdir, stat } from 'fs/promises'
import type { Dirent } from 'fs'
import { join } from 'path'
import { scanControl } from '../scan-control'
import { calculateFolderSize } from '../utils/fast-size'
import type { DetectedGame } from '../types'

/** Hasta que profundidad se reportan entradas. Mas abajo se suma pero no se lista. */
const MAX_REPORT_DEPTH = 3

/**
 * A partir de esta profundidad se delega el subarbol entero a robocopy de una sola vez,
 * en vez de seguir bajando con readdir. Ahi esta casi todo el trabajo, y robocopy lo hace
 * ~19x mas rapido que recorrerlo archivo por archivo desde Node.
 */
const DELEGATE_DEPTH = MAX_REPORT_DEPTH

/** Tope de filas devueltas, para no ahogar la tabla. */
const MAX_ITEMS = 300

/**
 * Carpetas de sistema que se saltan: recorrerlas es lento, requiere permisos que no
 * tenemos y el usuario no puede borrarlas de todas formas.
 */
const SKIPPED_ROOT_DIRS = new Set([
  '$recycle.bin',
  'system volume information',
  '$winreagent',
  '$windows.~bt',
  '$windows.~ws',
  'recovery',
  'config.msi',
  'windows',
  'perflogs'
])

export interface HeavyScanRoot {
  /** Carpeta desde la que se empieza a recorrer (normalmente la raiz del disco). */
  path: string
  /** Letra de unidad que se le asigna a las filas encontradas. */
  drive: string
}

export interface HeavyScanParams {
  roots: HeavyScanRoot[]
  minBytes: number
  /** Juegos ya detectados: se usan para no repetirlos ni listar sus carpetas contenedoras. */
  excludeGames: Array<{ path: string; sizeBytes: number }>
  onProgress?: (detail: string) => void
}

interface Candidate {
  name: string
  path: string
  sizeBytes: number
  drive: string
  kind: 'folder' | 'file'
}

interface WalkContext {
  drive: string
  minBytes: number
  out: Candidate[]
  onProgress?: (detail: string) => void
}

function normalize(path: string): string {
  return path.toLowerCase().replace(/[\\/]+/g, '\\').replace(/\\+$/, '')
}

function isInside(child: string, parent: string): boolean {
  return child.startsWith(parent + '\\')
}

/**
 * Baja con readdir mientras haya que reportar por nivel y delega el resto a robocopy.
 * Devuelve el tamano total del directorio.
 */
async function walk(dirPath: string, depth: number, ctx: WalkContext): Promise<number> {
  if (scanControl.cancelled) return 0
  if (scanControl.paused) await scanControl.gate()

  if (depth >= DELEGATE_DEPTH) {
    return calculateFolderSize(dirPath)
  }

  let entries: Dirent[]
  try {
    entries = await readdir(dirPath, { withFileTypes: true })
  } catch {
    return 0
  }

  let total = 0

  for (const entry of entries) {
    if (scanControl.cancelled) break

    // No se siguen junctions/symlinks: evita ciclos y contar la misma carpeta dos veces.
    if (entry.isSymbolicLink()) continue

    if (depth === 0 && SKIPPED_ROOT_DIRS.has(entry.name.toLowerCase())) continue

    const fullPath = join(dirPath, entry.name)

    if (entry.isDirectory()) {
      // Aviso en los niveles altos para que se vea donde va, en vez de parecer colgado.
      if (depth <= 1) ctx.onProgress?.(fullPath)

      const size = await walk(fullPath, depth + 1, ctx)
      total += size

      if (size >= ctx.minBytes) {
        ctx.out.push({
          name: entry.name,
          path: fullPath,
          sizeBytes: size,
          drive: ctx.drive,
          kind: 'folder'
        })
      }
    } else if (entry.isFile()) {
      try {
        const s = await stat(fullPath)
        total += s.size

        if (s.size >= ctx.minBytes) {
          ctx.out.push({
            name: entry.name,
            path: fullPath,
            sizeBytes: s.size,
            drive: ctx.drive,
            kind: 'file'
          })
        }
      } catch {}
    }
  }

  return total
}

/**
 * Descarta una carpeta si otra carpeta ya listada dentro de ella explica casi todo su
 * tamano: mostrar `D:\Games` (300 GB) y `D:\Games\Steam` (298 GB) es ruido, la util es
 * la mas concreta.
 */
function pruneDominatedParents(candidates: Candidate[]): Candidate[] {
  const folders = candidates.filter((c) => c.kind === 'folder')
  const byPath = folders.map((c) => ({ item: c, key: normalize(c.path) }))

  const dominated = new Set<string>()

  for (const parent of byPath) {
    for (const child of byPath) {
      if (child.key === parent.key) continue
      if (!isInside(child.key, parent.key)) continue
      if (child.item.sizeBytes >= parent.item.sizeBytes * 0.9) {
        dominated.add(parent.key)
        break
      }
    }
  }

  return candidates.filter((c) => c.kind !== 'folder' || !dominated.has(normalize(c.path)))
}

/**
 * Busca lo que mas ocupa en los discos, sea o no un juego.
 *
 * Opcional a proposito: recorre las raices enteras, asi que solo corre si el usuario lo
 * activa en Settings. Quien llama decide que raices pasar — solo unidades fijas, porque
 * recorrer un disco de red por SMB seria cuestion de horas.
 */
export async function scanHeavyItems({
  roots,
  minBytes,
  excludeGames,
  onProgress
}: HeavyScanParams): Promise<DetectedGame[]> {
  const excluded = excludeGames.map((g) => ({ path: normalize(g.path), sizeBytes: g.sizeBytes }))
  const candidates: Candidate[] = []

  for (const root of roots) {
    if (scanControl.cancelled) break

    onProgress?.(root.drive)
    await walk(root.path, 0, { drive: root.drive, minBytes, out: candidates, onProgress })
  }

  if (scanControl.cancelled) return []

  const pruned = pruneDominatedParents(candidates)

  const filtered = pruned.filter((c) => {
    const key = normalize(c.path)

    // Fuera lo que ya sale como juego, o esta dentro de la carpeta de un juego.
    if (excluded.some((g) => key === g.path || isInside(key, g.path))) return false

    // Fuera los contenedores: si los juegos que hay dentro explican casi todo su tamano,
    // la fila solo repite lo que la biblioteca ya muestra (p.ej. `steamapps`).
    const gamesInside = excluded
      .filter((g) => isInside(g.path, key))
      .reduce((sum, g) => sum + g.sizeBytes, 0)

    return gamesInside < c.sizeBytes * 0.9
  })

  filtered.sort((a, b) => b.sizeBytes - a.sizeBytes)

  return filtered.slice(0, MAX_ITEMS).map((c) => ({
    name: c.name,
    path: c.path,
    sizeBytes: c.sizeBytes,
    platform: 'other' as const,
    drive: c.drive,
    kind: c.kind
  }))
}
