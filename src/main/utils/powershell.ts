import { execFile } from 'child_process'
import type { ChildProcess } from 'child_process'

/**
 * Todos los scanners consultan Windows a traves de aqui (registro, Get-AppxPackage,
 * Win32_LogicalDisk...). Se lleva registro de los procesos en vuelo para poder matarlos
 * al cancelar: algunas de estas consultas tardan decenas de segundos y, sin esto,
 * cancelar un escaneo se quedaba esperando a que terminaran.
 */
const running = new Set<ChildProcess>()

export function abortPowerShell(): void {
  running.forEach((child) => {
    try {
      child.kill()
    } catch {}
  })
  running.clear()
}

export function runPowerShell(command: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const child = execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-Command', command],
      { maxBuffer: 50 * 1024 * 1024, windowsHide: true },
      (error, stdout, stderr) => {
        running.delete(child)
        if (error) {
          reject(new Error(`PowerShell error: ${stderr || error.message}`))
        } else {
          resolve(stdout.trim())
        }
      }
    )
    running.add(child)
  })
}

export async function runPowerShellJSON<T>(command: string): Promise<T> {
  const output = await runPowerShell(`${command} | ConvertTo-Json -Depth 5`)
  if (!output) return [] as unknown as T
  return JSON.parse(output)
}
