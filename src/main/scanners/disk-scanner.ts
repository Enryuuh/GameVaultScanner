import { runPowerShell } from '../utils/powershell'
import type { DiskInfo, DriveType } from '../types'

// Win32_LogicalDisk.DriveType
const DRIVE_TYPES: Record<number, DriveType> = {
  2: 'removable',
  3: 'fixed',
  4: 'network',
  5: 'optical'
}

interface RawDisk {
  Drive?: string
  Label?: string
  Size?: number
  Free?: number
  Type?: number
}

function toDiskInfo(raw: RawDisk, fallbackType: DriveType): DiskInfo | null {
  const drive = (raw.Drive || '').slice(0, 2).toUpperCase()
  if (!/^[A-Z]:$/.test(drive)) return null

  const total = raw.Size || 0
  const free = raw.Free || 0

  return {
    drive,
    label: raw.Label || drive,
    totalBytes: total,
    usedBytes: Math.max(total - free, 0),
    freeBytes: free,
    gamesBytes: 0,
    gameCount: 0,
    driveType: raw.Type !== undefined ? DRIVE_TYPES[raw.Type] || 'other' : fallbackType
  }
}

function parseList(output: string): RawDisk[] {
  if (!output) return []
  try {
    const raw = JSON.parse(output)
    return Array.isArray(raw) ? raw : [raw]
  } catch {
    return []
  }
}

/**
 * Win32_LogicalDisk es la fuente principal porque es la unica que dice el tipo de unidad,
 * y sin eso el escaneo de carpetas pesadas se pondria a recorrer un NAS por SMB.
 * Get-PSDrive queda como plan B si WMI falla.
 */
export async function scanDisks(): Promise<DiskInfo[]> {
  try {
    const output = await runPowerShell(`
      Get-CimInstance Win32_LogicalDisk -ErrorAction Stop | Where-Object { $_.Size -gt 0 } | ForEach-Object {
        [PSCustomObject]@{
          Drive = $_.DeviceID
          Label = $_.VolumeName
          Size  = [long]$_.Size
          Free  = [long]$_.FreeSpace
          Type  = [int]$_.DriveType
        }
      } | ConvertTo-Json -Depth 3
    `)

    const disks = parseList(output)
      .map((d) => toDiskInfo(d, 'other'))
      .filter((d): d is DiskInfo => d !== null)

    if (disks.length > 0) return disks
  } catch {}

  // Fallback: sin tipo de unidad. Se asume 'fixed' para no dejar la app sin discos.
  try {
    const output = await runPowerShell(`
      Get-PSDrive -PSProvider FileSystem | Where-Object { $_.Used -ne $null -or $_.Free -ne $null } | ForEach-Object {
        [PSCustomObject]@{
          Drive = $_.Root.Substring(0,2)
          Label = $_.Description
          Size  = [long]($_.Used + $_.Free)
          Free  = [long]$_.Free
        }
      } | ConvertTo-Json -Depth 3
    `)

    return parseList(output)
      .map((d) => toDiskInfo(d, 'fixed'))
      .filter((d): d is DiskInfo => d !== null)
  } catch {
    return []
  }
}
