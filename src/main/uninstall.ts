import { shell } from 'electron'
import { exec } from 'child_process'
import { runPowerShell } from './utils/powershell'
import type { DetectedGame, UninstallResult } from '../shared/types'

// GameVault nunca borra carpetas de juegos "reales" por su cuenta: siempre
// delega en el desinstalador oficial de cada plataforma (protocolo de Steam,
// Remove-AppxPackage para Xbox/MSIX, o el UninstallString que el propio
// instalador registró en Windows). Si no encontramos un desinstalador
// reconocido, el fallback es abrir la carpeta para que el usuario decida.

async function findRegistryUninstaller(installPath: string): Promise<string | null> {
  const normalize = (p: string): string => p.replace(/[\\/]+$/, '').toLowerCase()
  const target = normalize(installPath)

  try {
    const output = await runPowerShell(`
      $paths = @(
        'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall',
        'HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall',
        'HKCU:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall'
      )
      $results = @()
      foreach ($regPath in $paths) {
        Get-ChildItem $regPath -ErrorAction SilentlyContinue | ForEach-Object {
          $props = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
          if ($props.InstallLocation -and $props.UninstallString) {
            $results += [PSCustomObject]@{
              InstallLocation = $props.InstallLocation
              UninstallString = $props.UninstallString
            }
          }
        }
      }
      if ($results.Count -gt 0) { $results | ConvertTo-Json -Depth 3 }
    `)

    if (!output) return null

    const raw = JSON.parse(output)
    const items = Array.isArray(raw) ? raw : [raw]

    for (const item of items) {
      const loc = normalize(String(item.InstallLocation || ''))
      if (!loc) continue
      // Coincidencia exacta o de subcarpeta en cualquier sentido
      // (algunos instaladores registran una subcarpeta específica).
      if (loc === target || target.startsWith(loc + '\\') || loc.startsWith(target + '\\')) {
        return String(item.UninstallString)
      }
    }
  } catch {}

  return null
}

export async function uninstallGame(game: DetectedGame): Promise<UninstallResult> {
  switch (game.platform) {
    case 'steam': {
      if (!game.appId) {
        return { ok: false, action: 'unsupported', message: 'No se encontró el AppID de Steam para este juego.' }
      }
      await shell.openExternal(`steam://uninstall/${game.appId}`)
      return { ok: true, action: 'steam', message: 'Se abrió Steam. Confirma la desinstalación desde el cliente.' }
    }

    case 'xbox': {
      if (!game.appId) {
        return { ok: false, action: 'unsupported', message: 'No se encontró el paquete de Xbox/MS Store para este juego.' }
      }
      try {
        const escaped = game.appId.replace(/'/g, "''")
        await runPowerShell(`Remove-AppxPackage -Package '${escaped}'`)
        return { ok: true, action: 'appx', message: 'Juego desinstalado correctamente.' }
      } catch (err) {
        return { ok: false, action: 'appx', message: `No se pudo desinstalar: ${(err as Error).message}` }
      }
    }

    case 'epic': {
      await shell.openExternal('com.epicgames.launcher://apps')
      return { ok: true, action: 'launcher', message: 'Se abrió Epic Games Launcher. Desinstala el juego desde ahí.' }
    }

    case 'battlenet': {
      await shell.openExternal('battlenet://')
      return { ok: true, action: 'launcher', message: 'Se abrió Battle.net. Desinstala el juego desde ahí.' }
    }

    case 'ea':
    case 'ubisoft':
    case 'gog':
    case 'other': {
      const uninstallString = await findRegistryUninstaller(game.path)
      if (uninstallString) {
        // El UninstallString viene del registro de Windows (mismo dato que usa
        // "Agregar o quitar programas"), no de entrada de usuario: se ejecuta
        // tal cual, dejando que el propio desinstalador muestre su UI/confirmación.
        exec(uninstallString, () => {})
        return { ok: true, action: 'registry-uninstaller', message: 'Se abrió el desinstalador del juego.' }
      }
      shell.showItemInFolder(game.path)
      return {
        ok: false,
        action: 'open-folder',
        message: 'No se encontró un desinstalador registrado. Se abrió la carpeta del juego.'
      }
    }

    default: {
      shell.showItemInFolder(game.path)
      return {
        ok: false,
        action: 'open-folder',
        message: 'Esta plataforma no soporta desinstalación automática. Se abrió la carpeta del juego.'
      }
    }
  }
}
