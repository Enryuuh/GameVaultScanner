import { stat, readdir } from 'fs/promises'
import type { Dirent } from 'fs'
import { join } from 'path'
import { scanControl } from '../scan-control'

/**
 * Tope global de operaciones de disco simultaneas.
 *
 * Antes esto era un Promise.all sin limite sobre cada entrada, recursivo: una biblioteca
 * de Steam grande llegaba a lanzar miles de stat() a la vez y podia agotar los descriptores
 * de archivo (EMFILE).
 */
const MAX_CONCURRENT_FS_OPS = 48

/** Entradas de un mismo directorio procesadas en paralelo (acota el fan-out del arbol). */
const PER_DIRECTORY_CONCURRENCY = 8

let activeOps = 0
const opQueue: Array<() => void> = []

function acquire(): Promise<void> {
  if (activeOps < MAX_CONCURRENT_FS_OPS) {
    activeOps++
    return Promise.resolve()
  }
  return new Promise<void>((resolve) => opQueue.push(resolve))
}

function release(): void {
  const next = opQueue.shift()
  // Cede el hueco directamente al siguiente en cola en vez de bajar y volver a subir.
  if (next) next()
  else activeOps--
}

async function withSlot<T>(fn: () => Promise<T>, fallback: T): Promise<T> {
  await acquire()
  try {
    return await fn()
  } catch {
    return fallback
  } finally {
    release()
  }
}

async function mapLimit<T, R>(
  items: T[],
  limit: number,
  fn: (item: T) => Promise<R>
): Promise<R[]> {
  const results: R[] = new Array(items.length)
  let cursor = 0

  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    for (;;) {
      const i = cursor++
      if (i >= items.length) return
      results[i] = await fn(items[i])
    }
  })

  await Promise.all(workers)
  return results
}

/**
 * Tamano total de una carpeta.
 *
 * Se probo delegar esto a `robocopy /L` (el recorredor nativo de Windows) pensando que
 * seria mas rapido, y medido resulta ~3x MAS LENTO que este recorrido: el coste de lanzar
 * un proceso por carpeta supera lo que ahorra, y aqui ya se recorre en paralelo.
 */
export async function calculateFolderSize(folderPath: string): Promise<number> {
  if (scanControl.cancelled) return 0
  if (scanControl.paused) await scanControl.gate()

  const entries = await withSlot<Dirent[]>(
    () => readdir(folderPath, { withFileTypes: true }),
    []
  )

  if (entries.length === 0) return 0

  const sizes = await mapLimit(entries, PER_DIRECTORY_CONCURRENCY, async (entry) => {
    // Junctions y symlinks: no se siguen. Evita ciclos infinitos y contar dos veces
    // la misma carpeta (Windows los usa en AppData y en bibliotecas movidas).
    if (entry.isSymbolicLink()) return 0

    const fullPath = join(folderPath, entry.name)

    if (entry.isFile()) {
      const s = await withSlot(() => stat(fullPath), null)
      return s ? s.size : 0
    }

    if (entry.isDirectory()) {
      return calculateFolderSize(fullPath)
    }

    return 0
  })

  return sizes.reduce((a, b) => a + b, 0)
}

export function getDriveLetter(filePath: string): string {
  const match = filePath.match(/^([A-Za-z]:)/)
  return match ? match[1].toUpperCase() : 'C:'
}
