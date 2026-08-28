import { execFile } from 'child_process'
import type { ChildProcess } from 'child_process'
import { scanControl } from '../scan-control'
import { calculateFolderSizeJS } from './size-calculator'

/**
 * Tamano de carpeta usando robocopy en modo listado (/L: no copia nada).
 *
 * robocopy es el recorredor de directorios nativo de Windows y es ~19x mas rapido que
 * recorrer el arbol desde Node haciendo un stat() por archivo. Medido sobre node_modules
 * (15.233 archivos): 3.790 ms recorriendo en JS contra 200 ms con robocopy, y el total
 * de bytes coincide exactamente.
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

  await acquire()
  let bytes: number | null = null
  try {
    bytes = await robocopySize(folderPath)
  } catch {
    bytes = null
  } finally {
    release()
  }

  if (bytes !== null) return bytes
  if (scanControl.cancelled) return 0

  return calculateFolderSizeJS(folderPath)
}
