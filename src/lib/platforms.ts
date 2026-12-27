import type { DetectedGame, Platform } from './types'

export const PLATFORMS: { id: Platform; label: string; hint?: string }[] = [
  { id: 'steam', label: 'Steam' },
  { id: 'epic', label: 'Epic Games' },
  { id: 'xbox', label: 'Xbox y Microsoft Store' },
  { id: 'ea', label: 'EA App' },
  { id: 'ubisoft', label: 'Ubisoft Connect' },
  { id: 'battlenet', label: 'Battle.net' },
  { id: 'gog', label: 'GOG Galaxy' },
  { id: 'emulator', label: 'Emuladores', hint: 'RetroArch, Dolphin, PCSX2 y otros' },
  { id: 'other', label: 'Fuera de tiendas', hint: 'Riot, Rockstar, Roblox, Minecraft y similares' }
]

const SHORT: Record<Platform, string> = {
  steam: 'Steam', epic: 'Epic', gog: 'GOG', xbox: 'Xbox', battlenet: 'Battle.net',
  ubisoft: 'Ubisoft', ea: 'EA', emulator: 'Emulador', other: 'Otra'
}

export const platformName = (p: Platform): string => SHORT[p]

/** Que va a pasar exactamente al confirmar, segun quien desinstala. */
export function uninstallNotice(game: DetectedGame): string {
  if (game.appId === 'minecraft') {
    return 'Se abrirá su carpeta. Dentro están tus mundos: haz una copia antes de borrar nada.'
  }
  switch (game.platform) {
    case 'steam': return 'Se abrirá Steam para que confirmes la desinstalación.'
    case 'xbox': return 'Windows lo quitará de inmediato, sin volver a preguntar.'
    case 'epic': return 'Se abrirá Epic Games Launcher. Desinstálalo desde tu biblioteca.'
    case 'battlenet': return 'Se abrirá Battle.net. Desinstálalo desde ahí.'
    case 'emulator': return 'No tiene desinstalador. Se abrirá su carpeta para que la borres tú.'
    default: return 'Se abrirá el desinstalador del juego. Si no tiene, se abrirá su carpeta.'
  }
}
