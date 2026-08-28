import { contextBridge, ipcRenderer } from 'electron'
import type { ScanProgress, ElectronAPI } from '../shared/types'

export type { AppSettings, ElectronAPI } from '../shared/types'

const api: ElectronAPI = {
  startScan: (options) => ipcRenderer.invoke('scan:start', options),
  cancelScan: () => ipcRenderer.invoke('scan:cancel'),
  pauseScan: () => ipcRenderer.invoke('scan:pause'),
  resumeScan: () => ipcRenderer.invoke('scan:resume'),
  getDiskInfo: () => ipcRenderer.invoke('disk:info'),
  loadCache: () => ipcRenderer.invoke('cache:load'),
  onScanProgress: (callback) => {
    const handler = (_: unknown, progress: ScanProgress): void => callback(progress)
    ipcRenderer.on('scan:progress', handler)
    return () => ipcRenderer.removeListener('scan:progress', handler)
  },
  minimizeWindow: () => ipcRenderer.send('window:minimize'),
  maximizeWindow: () => ipcRenderer.send('window:maximize'),
  closeWindow: () => ipcRenderer.send('window:close'),
  loadSettings: () => ipcRenderer.invoke('settings:load'),
  saveSettings: (settings) => ipcRenderer.invoke('settings:save', settings),
  clearCache: () => ipcRenderer.invoke('cache:clear'),
  openPath: (path) => ipcRenderer.invoke('path:open', path),
  selectFolder: () => ipcRenderer.invoke('dialog:selectFolder'),
  uninstallGame: (game) => ipcRenderer.invoke('game:uninstall', game)
}

contextBridge.exposeInMainWorld('api', api)
