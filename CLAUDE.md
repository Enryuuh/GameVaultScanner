# GameVault Scanner

Aplicación de escritorio (Electron) que escanea todos los discos duros del PC y detecta videojuegos instalados de múltiples plataformas, mostrando su tamaño y ubicación.

## Stack

- **Electron 33** + **electron-vite** (bundler)
- **React 19** + **TypeScript** (renderer)
- **Tailwind CSS 4** (estilos)
- **Zustand** (estado global)
- **Recharts** (gráficos de disco)
- **Lucide React** (iconos)

## Estructura del proyecto

```
src/
├── shared/                  # Tipos compartidos entre main y renderer
│   └── types.ts              # Platform, DetectedGame, DiskInfo, ScanProgress, ScanResults
├── main/                    # Proceso principal de Electron
│   ├── index.ts             # Ventana principal, app lifecycle
│   ├── ipc-handlers.ts      # Handlers IPC (scan, cache, window controls)
│   ├── scan-control.ts      # Pausa/cancelacion cooperativa (singleton)
│   ├── types.ts             # Tipos compartidos (DetectedGame, DiskInfo, etc.)
│   └── scanners/            # Escáneres por plataforma
│       ├── disk-scanner.ts      # Info de discos (Win32_LogicalDisk; da DriveType)
│       ├── heavy-scanner.ts     # Carpetas/archivos pesados que no son juegos (opt-in)
│       ├── custom-path-scanner.ts # Rutas anadidas por el usuario en Settings
│       ├── steam-scanner.ts     # Steam (libraryfolders.vdf + appmanifest)
│       ├── epic-scanner.ts      # Epic Games (.item files)
│       ├── battlenet-scanner.ts # Battle.net (registro Windows)
│       ├── gog-scanner.ts       # GOG Galaxy (registro Windows)
│       ├── xbox-scanner.ts      # Xbox/Microsoft Store (WindowsApps)
│       ├── ubisoft-scanner.ts   # Ubisoft Connect (registro)
│       ├── ea-scanner.ts        # EA App/Origin (registro)
│       ├── emulator-scanner.ts  # RetroArch, Dolphin, PCSX2, Cemu, Ryujinx, etc.
│       └── registry-scanner.ts  # Fallback: registro de Windows (Uninstall keys)
├── preload/                 # Preload script (API bridge)
│   └── index.ts
└── renderer/                # Frontend React
    └── src/
        ├── App.tsx              # Layout principal con 2 vistas (Dashboard/Juegos)
        ├── store/scan-store.ts  # Zustand store (games, disks, scanning state)
        └── components/
            ├── dashboard/       # DiskOverview, DiskChart, ScanProgress
            ├── games/           # GameList, GameCard, GameFilters, PlatformBadge
            └── layout/          # TitleBar (custom), Sidebar
```

## Comandos

- `npm run dev` — Abrir en modo desarrollo (requiere `unset ELECTRON_RUN_AS_NODE` en bash)
- `npm run build` — Build de producción (electron-vite build)
- `npm run build:win` — Build + empaquetado Windows (electron-builder)

## Packaging manual (workaround winCodeSign)

electron-builder falla por symlinks de macOS en winCodeSign. Workaround automatizado en `scripts/pack-win.ps1`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/pack-win.ps1
```

El script hace, en orden: build (`electron-vite build`) → empaquetado sin firma (`electron-builder --win --dir`) → generación manual del `app.asar` con dependencias de producción (`npm install --omit=dev` + `@electron/asar pack`) → zip del release (`7za`) con el nombre `GameVaultScanner-v<version>-win64.zip` tomado de `package.json`.

## Notas importantes

- La app usa `frame: false` con TitleBar custom (drag region + botones min/max/close)
- Cache de escaneo se guarda en `%APPDATA%/gamevault-scanner/cache.json` (24h TTL)
- Los scanners usan registro de Windows (`reg query`) y lectura directa de archivos de config de cada launcher
- Los tamanos de carpeta se miden en `utils/fast-size.ts`, que es un hibrido medido:
  - Carpeta con subcarpetas -> `robocopy /L` (recorredor nativo). Sobre `D:\proyectos`
    (917.128 archivos): 54 s contra 652 s recorriendo desde Node, o sea 12x
  - Carpeta hoja (sin subcarpetas) -> `stat` directo. Lanzar un proceso cuesta ~300 ms y
    en carpetas pequenas sale perdiendo (360 ms robocopy contra 107 ms recorriendola)
  - `size-calculator.ts` mantiene el recorrido en JS, usado como plan B y para las hojas
  - Al cancelar hay que matar los robocopy en vuelo (`abortSizeProbes`)
- `scan:start` recibe `ScanOptions` desde el renderer; el proceso main NO lee `settings.json`
  por su cuenta
- `npm run typecheck` es necesario: `electron-vite build` no comprueba tipos
- El tema visual es oscuro (gaming aesthetic), colores definidos en Tailwind
- GitHub repo: https://github.com/Enryuuh/GameVaultScanner
