import { readdir } from 'fs/promises'
import { join } from 'path'
import { getDriveLetter } from '../utils/size-calculator'
import { calculateFolderSize } from '../utils/fast-size'
import { scanControl } from '../scan-control'
import type { DetectedGame } from '../types'

/**
 * Escanea las carpetas que el usuario agrego en Settings > Scan Paths.
 * Cada subcarpeta inmediata se trata como una instalacion candidata.
 */
export async function scanCustomPaths(paths: string[]): Promise<DetectedGame[]> {
  const games: DetectedGame[] = []

  for (const root of paths) {
    if (scanControl.cancelled) break

    try {
      const entries = await readdir(root, { withFileTypes: true })

      for (const entry of entries) {
        if (scanControl.cancelled) break
        if (!entry.isDirectory() || entry.isSymbolicLink()) continue

        const fullPath = join(root, entry.name)
        const sizeBytes = await calculateFolderSize(fullPath)
        if (sizeBytes === 0) continue

        games.push({
          name: entry.name,
          path: fullPath,
          sizeBytes,
          platform: 'other',
          drive: getDriveLetter(fullPath),
          kind: 'game'
        })
      }
    } catch {}
  }

  return games
}
