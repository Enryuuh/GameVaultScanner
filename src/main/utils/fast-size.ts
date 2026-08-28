import { execFile } from 'child_process'
import type { ChildProcess } from 'child_process'
import { readdir, stat } from 'fs/promises'
import type { Dirent } from 'fs'
import { join } from 'path'
import { scanControl } from '../scan-control'
import { calculateFolderSize as walkInJS } from './size-calculator'

/**
 * Tamano de carpeta usando robocopy en modo listado (/L: no copia nada).
 *
 * robocopy es el recorredor de directorios nativo de Windows. Medido sobre D:\proyectos
 * (917.128 archivos, 114 GB): 54 s con robocopy contra 652 s recorriendo el arbol desde
 * Node, o sea 12x. El total de bytes coincide exactamente.
 *
 * Pero lanzar un proceso cuesta ~300 ms, asi que en carpetas pequenas SALE PERDIENDO:
 * sobre una de 0,07 GB, 360 ms con robocopy contra 107 ms recorriendola. Por eso las
 * carpetas hoja (sin subcarpetas) se resuelven aqui mismo sin lanzar nada.
 */

/** Procesos robocopy simultaneos. Mas no acelera: el cuello es el disco. */
const MAX_PARALLEL_PROBES = 6

const running = new Set<ChildProcess>()

let activeProbes = 0
const probeQueue: Array<() => void> = []

function acquire(): Promise<void> {
  if (activeProbes < MAX_PARALLEL_PROBES) {
    activeProbes++
    return Promise.resolve()
  }
  return new Promise<void>((resolve) => probeQueue.push(resolve))
}

function release(): void {
  const next = probeQueue.shift()
  if (next) next()
  else activeProbes--
}

/** Mata los robocopy en vuelo. Se llama al cancelar para que pare de inmediato. */
export function abortSizeProbes(): void {
  running.forEach((child) => {
    try {
      child.kill()
    } catch {}
  })
  running.clear()
}

interface ShallowRead {
  hasSubdirs: boolean
  files: Dirent[]
}

async function readShallow(folderPath: string): Promise<ShallowRead | null> {
  try {
    const entries = await readdir(folderPath, { withFileTypes: true })
    return {
      hasSubdirs: entries.some((e) => e.isDirectory() && !e.isSymbolicLink()),
      files: entries.filter((e) => e.isFile() && !e.isSymbolicLink())
    }
  } catch {
    return null
  }
}

function parseTotalBytes(output: string): number | null {
  // La etiqueta no se traduce en la mayoria de locales, pero el separador si varia:
  // "Bytes :" en ingles, "Bytes:" en espanol.
  const match = /^\s*Bytes\s*:\s*(\d+)/m.exec(output)
  if (match) return Number(match[1])

  // Plan B independiente del idioma: la tabla resumen siempre tiene las filas
  // directorios / archivos / bytes / tiempos en ese orden.
  const rows = output.match(/^\s*\S[^:\n]*:\s+\d+\s+\d+\s+\d+/gm)
  if (rows && rows.length >= 3) {
    const bytesRow = /:\s+(\d+)/.exec(rows[2])
    if (bytesRow) return Number(bytesRow[1])
  }

  return null
}

function robocopySize(folderPath: string): Promise<number | null> {
  return new Promise((resolve) => {
    // /L lista sin copiar, /S recursivo, /XJ ignora junctions (igual que el recorrido JS),
    // /NFL /NDL /NJH dejan solo el resumen, /R:0 /W:0 no reintenta en archivos bloqueados.
    const child = execFile(
      'robocopy',
      [folderPath, 'NULL', '/L', '/S', '/NJH', '/NFL', '/NDL', '/BYTES', '/XJ', '/R:0', '/W:0'],
      { maxBuffer: 8 * 1024 * 1024, windowsHide: true },
      (error, stdout) => {
        running.delete(child)
        // robocopy usa codigos de salida <8 para exito (1 = "habria copiado archivos"),
        // asi que execFile los reporta como error aunque haya ido bien.
        const output = stdout || (error as { stdout?: string } | null)?.stdout || ''
        resolve(parseTotalBytes(output))
      }
    )
    running.add(child)
  })
}

/**
 * Tamano total de una carpeta. Usa robocopy y cae al recorrido en JS si no esta
 * disponible o no se pudo interpretar la salida.
 */
export async function calculateFolderSize(folderPath: string): Promise<number> {
  if (scanControl.cancelled) return 0
  if (scanControl.paused) await scanControl.gate()

  // Una carpeta sin subcarpetas se resuelve con unos pocos stat: lanzar un proceso para
  // eso costaria mas que el trabajo en si, y la mayoria de carpetas del disco son asi.
  const shallow = await readShallow(folderPath)
  if (shallow && !shallow.hasSubdirs) {
    let total = 0
    for (const entry of shallow.files) {
      if (scanControl.cancelled) return 0
      try {
        total += (await stat(join(folderPath, entry.name))).size
      } catch {}
    }
    return total
  }

  await acquire()
  let bytes: number | null = null
  try {
    // Se pudo cancelar mientras esperaba turno: abortSizeProbes solo mata los que ya
    // estaban corriendo, y sin esto la cola seguiria lanzando procesos nuevos.
    if (scanControl.cancelled) return 0
    bytes = await robocopySize(folderPath)
  } catch {
    bytes = null
  } finally {
    release()
  }

  if (bytes !== null) return bytes
  if (scanControl.cancelled) return 0

  return walkInJS(folderPath)
}
