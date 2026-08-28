import { readdir, stat } from 'fs/promises'
import type { Dirent } from 'fs'
import { join } from 'path'
import { scanControl } from '../scan-control'
import type { DetectedGame } from '../types'

/** Hasta que profundidad se reportan entradas. Mas abajo se suma pero no se lista. */
const MAX_REPORT_DEPTH = 3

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
  excludePaths: string[]
  onProgress?: (detail: string) => void
}

interface Candidate {
  name: string
  path: string
  sizeBytes: number
  drive: string
  kind: 'folder' | 'file'
}

function normalize(path: string): string {
  return path.toLowerCase().replace(/[\\/]+/g, '\\').replace(/\\+$/, '')
}

function isInside(child: string, parent: string): boolean {
  return child.startsWith(parent + '\\')
}

/**
 * Recorre un directorio devolviendo su tamano total y registrando por el camino las
 * entradas que superan el umbral.
 */
async function walk(
  dirPath: string,
  depth: number,
  drive: string,
  minBytes: number,
  out: Candidate[]
): Promise<number> {
  if (scanControl.cancelled) return 0
  if (scanControl.paused) await scanControl.gate()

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
      const size = await walk(fullPath, depth + 1, drive, minBytes, out)
      total += size

      if (size >= minBytes && depth < MAX_REPORT_DEPTH) {
        out.push({ name: entry.name, path: fullPath, sizeBytes: size, drive, kind: 'folder' })
      }
    } else if (entry.isFile()) {
      try {
        const s = await stat(fullPath)
        total += s.size

        if (s.size >= minBytes && depth <= MAX_REPORT_DEPTH) {
          out.push({ name: entry.name, path: fullPath, sizeBytes: s.size, drive, kind: 'file' })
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
  excludePaths,
  onProgress
}: HeavyScanParams): Promise<DetectedGame[]> {
  const excluded = excludePaths.map(normalize)
  const candidates: Candidate[] = []

  for (const root of roots) {
    if (scanControl.cancelled) break

    onProgress?.(`Recorriendo ${root.drive}`)
    await walk(root.path, 0, root.drive, minBytes, candidates)
  }

  if (scanControl.cancelled) return []

  const pruned = pruneDominatedParents(candidates)

  // Fuera lo que ya sale como juego (o esta dentro de la carpeta de un juego).
  const filtered = pruned.filter((c) => {
    const key = normalize(c.path)
    return !excluded.some((game) => key === game || isInside(key, game))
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
