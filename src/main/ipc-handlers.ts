import { ipcMain, BrowserWindow, app, shell, dialog } from 'electron'
import { readFile, writeFile, mkdir, access, unlink } from 'fs/promises'
import { join } from 'path'
import { scanDisks } from './scanners/disk-scanner'
import { scanSteam } from './scanners/steam-scanner'
import { scanEpic } from './scanners/epic-scanner'
import { scanBattleNet } from './scanners/battlenet-scanner'
import { scanGog } from './scanners/gog-scanner'
import { scanXbox } from './scanners/xbox-scanner'
import { scanUbisoft } from './scanners/ubisoft-scanner'
import { scanEa } from './scanners/ea-scanner'
import { scanRegistry } from './scanners/registry-scanner'
import { scanEmulators } from './scanners/emulator-scanner'
import { scanCustomPaths } from './scanners/custom-path-scanner'
import { scanHeavyItems } from './scanners/heavy-scanner'
import { uninstallGame } from './uninstall'
import { scanControl } from './scan-control'
import { abortSizeProbes } from './utils/fast-size'
import { abortPowerShell } from './utils/powershell'
import { SCAN_RESULTS_VERSION } from './types'
import type {
  DetectedGame,
  DiskInfo,
  Platform,
  ScanError,
  ScanOptions,
  ScanResults,
  ScanProgress
} from './types'

const CACHE_MAX_AGE = 24 * 60 * 60 * 1000 // 24 hours

/** Minimo entre avisos de progreso del escaneo de carpetas pesadas. */
const HEAVY_PROGRESS_INTERVAL = 300

const DEFAULT_OPTIONS: ScanOptions = {
  platformToggles: {
    steam: true,
    epic: true,
    gog: true,
    xbox: true,
    battlenet: true,
    ubisoft: true,
    ea: true,
    emulator: true,
    other: true
  },
  scanPaths: [],
  includeHeavyFolders: false,
  heavyMinBytes: 1024 ** 3
}

interface PlatformScanner {
  platform: Platform
  name: string
  fn: () => Promise<DetectedGame[]>
}

const PLATFORM_SCANNERS: PlatformScanner[] = [
  { platform: 'steam', name: 'Steam', fn: scanSteam },
  { platform: 'epic', name: 'Epic Games', fn: scanEpic },
  { platform: 'battlenet', name: 'Battle.net', fn: scanBattleNet },
  { platform: 'gog', name: 'GOG Galaxy', fn: scanGog },
  { platform: 'xbox', name: 'Xbox / MS Store', fn: scanXbox },
  { platform: 'ubisoft', name: 'Ubisoft Connect', fn: scanUbisoft },
  { platform: 'ea', name: 'EA App / Origin', fn: scanEa },
  { platform: 'emulator', name: 'Emuladores', fn: scanEmulators },
  { platform: 'other', name: 'Registro de Windows', fn: scanRegistry }
]

function getCachePaths(): { dir: string; file: string } {
  const dir = join(app.getPath('appData'), 'gamevault-scanner')
  return { dir, file: join(dir, 'cache.json') }
}

function sendProgress(win: BrowserWindow, progress: ScanProgress): void {
  if (win.isDestroyed()) return
  win.webContents.send('scan:progress', progress)
}

function normalizeOptions(raw: Partial<ScanOptions> | undefined): ScanOptions {
  return {
    platformToggles: { ...DEFAULT_OPTIONS.platformToggles, ...(raw?.platformToggles || {}) },
    scanPaths: Array.isArray(raw?.scanPaths) ? raw.scanPaths : [],
    includeHeavyFolders: raw?.includeHeavyFolders === true,
    heavyMinBytes:
      typeof raw?.heavyMinBytes === 'number' && raw.heavyMinBytes > 0
        ? raw.heavyMinBytes
        : DEFAULT_OPTIONS.heavyMinBytes
  }
}

function deduplicateGames(games: DetectedGame[]): DetectedGame[] {
  const seen = new Map<string, DetectedGame>()

  // Priority: specific platforms first, then 'other'
  const platformPriority: Record<string, number> = {
    steam: 10,
    epic: 9,
    battlenet: 8,
    gog: 7,
    ubisoft: 6,
    ea: 5,
    xbox: 4,
    emulator: 3,
    other: 1
  }

  for (const game of games) {
    const key = game.path.toLowerCase().replace(/[\\/]+/g, '/').replace(/\/+$/, '')
    const existing = seen.get(key)

    if (!existing || (platformPriority[game.platform] || 0) > (platformPriority[existing.platform] || 0)) {
      seen.set(key, game)
    }
  }

  return Array.from(seen.values())
}

function aggregateDisksWithGames(disks: DiskInfo[], games: DetectedGame[]): DiskInfo[] {
  return disks.map((disk) => {
    const diskGames = games.filter((g) => g.drive === disk.drive)
    return {
      ...disk,
      gamesBytes: diskGames.reduce((sum, g) => sum + g.sizeBytes, 0),
      gameCount: diskGames.length
    }
  })
}

async function loadCache(): Promise<ScanResults | null> {
  try {
    const { file } = getCachePaths()
    await access(file)
    const content = await readFile(file, 'utf-8')
    const cached = JSON.parse(content) as ScanResults

    // Un cache de una version anterior parsea sin error pero le faltan campos:
    // se descarta en vez de dejar que llegue a medias al renderer.
    if (cached.version !== SCAN_RESULTS_VERSION) return null

    if (Date.now() - cached.scannedAt < CACHE_MAX_AGE) {
      return cached
    }
  } catch {}
  return null
}

async function saveCache(results: ScanResults): Promise<void> {
  try {
    const { dir, file } = getCachePaths()
    await mkdir(dir, { recursive: true })
    await writeFile(file, JSON.stringify(results))
  } catch {}
}

export function registerIpcHandlers(): void {
  ipcMain.handle('disk:info', async () => {
    return scanDisks()
  })

  ipcMain.handle('cache:load', async () => {
    return loadCache()
  })

  ipcMain.handle('scan:start', async (event, rawOptions?: Partial<ScanOptions>) => {
    const win = BrowserWindow.fromWebContents(event.sender)
    if (!win) return null

    const options = normalizeOptions(rawOptions)
    scanControl.begin()

    const active = PLATFORM_SCANNERS.filter((s) => options.platformToggles[s.platform] !== false)
    const hasCustomPaths = options.scanPaths.length > 0

    // Fases: discos + cada scanner activo + rutas propias + carpetas pesadas
    const total =
      1 + active.length + (hasCustomPaths ? 1 : 0) + (options.includeHeavyFolders ? 1 : 0)

    let completed = 0
    const errors: ScanError[] = []

    const advance = (phase: string, detail?: string, level?: 'info' | 'error'): void => {
      completed++
      sendProgress(win, { phase, current: completed, total, detail, level })
    }

    sendProgress(win, { phase: 'Escaneando discos...', current: 0, total })
    const disks = await scanDisks()
    advance('Discos leidos', `${disks.length} unidades`)

    const allGames: DetectedGame[] = []

    // El progreso se reporta al TERMINAR cada scanner. Antes se emitia al lanzarlos,
    // asi que la barra saltaba casi al 100% de golpe y se quedaba ahi hasta el final.
    await Promise.all(
      active.map(async (scanner) => {
        try {
          const found = await scanner.fn()
          allGames.push(...found)
          advance(`${scanner.name} completado`, `${found.length} juegos`)
        } catch (err) {
          if (scanControl.cancelled) {
            // El fallo es que le matamos el proceso al cancelar, no un error del scanner.
            advance(`${scanner.name} interrumpido`)
            return
          }
          const message = err instanceof Error ? err.message : String(err)
          errors.push({ source: scanner.name, message })
          advance(`${scanner.name} fallo`, message, 'error')
        }
      })
    )

    if (hasCustomPaths && !scanControl.cancelled) {
      try {
        const found = await scanCustomPaths(options.scanPaths)
        allGames.push(...found)
        advance('Rutas personalizadas completadas', `${found.length} carpetas`)
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err)
        errors.push({ source: 'Rutas personalizadas', message })
        advance('Rutas personalizadas fallaron', message, 'error')
      }
    }

    const dedupedGames = deduplicateGames(allGames)
    dedupedGames.sort((a, b) => b.sizeBytes - a.sizeBytes)

    let heavyItems: DetectedGame[] = []
    let lastHeavyProgress = 0
    if (options.includeHeavyFolders && !scanControl.cancelled) {
      try {
        heavyItems = await scanHeavyItems({
          // Solo unidades fijas: recorrer un disco de red por SMB tardaria horas.
          roots: disks
            .filter((d) => d.driveType === 'fixed')
            .map((d) => ({ path: `${d.drive}\\`, drive: d.drive })),
          minBytes: options.heavyMinBytes,
          excludeGames: dedupedGames.map((g) => ({ path: g.path, sizeBytes: g.sizeBytes })),
          onProgress: (detail) => {
            // Se emite una carpeta por aviso; sin freno son miles de mensajes IPC
            // y de lineas de log para algo que solo se mira de reojo.
            const now = Date.now()
            if (now - lastHeavyProgress < HEAVY_PROGRESS_INTERVAL) return
            lastHeavyProgress = now
            sendProgress(win, {
              phase: 'Analizando carpetas pesadas...',
              current: completed,
              total,
              detail
            })
          }
        })
        advance('Carpetas pesadas analizadas', `${heavyItems.length} entradas`)
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err)
        errors.push({ source: 'Carpetas pesadas', message })
        advance('Carpetas pesadas fallaron', message, 'error')
      }
    }

    const cancelled = scanControl.cancelled

    const scanResults: ScanResults = {
      version: SCAN_RESULTS_VERSION,
      games: dedupedGames,
      heavyItems,
      disks: aggregateDisksWithGames(disks, dedupedGames),
      scannedAt: Date.now(),
      errors,
      cancelled
    }

    // Un escaneo cancelado deja tamanos a medias: no se guarda en cache ni reemplaza
    // los datos buenos que el renderer ya tenia.
    if (!cancelled) {
      await saveCache(scanResults)
    }

    sendProgress(win, {
      phase: cancelled ? 'Escaneo cancelado' : 'Escaneo completado',
      current: total,
      total,
      detail: cancelled ? 'Resultados descartados' : `${dedupedGames.length} juegos encontrados`,
      level: cancelled ? 'error' : 'info'
    })

    return scanResults
  })

  ipcMain.handle('scan:cancel', async () => {
    scanControl.cancel()
    // Mata los procesos hijo en vuelo. Sin esto, cancelar tenia que esperar a que
    // terminaran consultas como Get-AppxPackage, que tardan decenas de segundos.
    abortSizeProbes()
    abortPowerShell()
  })

  ipcMain.handle('scan:pause', async () => {
    scanControl.pause()
  })

  ipcMain.handle('scan:resume', async () => {
    scanControl.resume()
  })

  // Settings
  ipcMain.handle('settings:load', async () => {
    try {
      const { dir } = getCachePaths()
      const file = join(dir, 'settings.json')
      await access(file)
      const content = await readFile(file, 'utf-8')
      return JSON.parse(content)
    } catch {
      return null
    }
  })

  ipcMain.handle('settings:save', async (_event, settings) => {
    try {
      const { dir } = getCachePaths()
      await mkdir(dir, { recursive: true })
      await writeFile(join(dir, 'settings.json'), JSON.stringify(settings, null, 2))
    } catch {}
  })

  ipcMain.handle('cache:clear', async () => {
    try {
      const { file } = getCachePaths()
      await unlink(file)
      return true
    } catch {
      return false
    }
  })

  ipcMain.handle('path:open', async (_event, path: string) => {
    shell.showItemInFolder(path)
  })

  ipcMain.handle('game:uninstall', async (_event, game: DetectedGame) => {
    return uninstallGame(game)
  })

  ipcMain.handle('dialog:selectFolder', async () => {
    const result = await dialog.showOpenDialog({
      properties: ['openDirectory'],
      title: 'Select Scan Folder'
    })
    if (result.canceled || result.filePaths.length === 0) return null
    return result.filePaths[0]
  })

  // Window controls
  ipcMain.on('window:minimize', (event) => {
    BrowserWindow.fromWebContents(event.sender)?.minimize()
  })

  ipcMain.on('window:maximize', (event) => {
    const win = BrowserWindow.fromWebContents(event.sender)
    if (win?.isMaximized()) {
      win.unmaximize()
    } else {
      win?.maximize()
    }
  })

  ipcMain.on('window:close', (event) => {
    BrowserWindow.fromWebContents(event.sender)?.close()
  })
}
