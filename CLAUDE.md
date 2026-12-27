# GameVault Scanner

Aplicación de escritorio para Windows que encuentra los videojuegos instalados, con su tamaño, ubicación y tienda.

## Stack

- **Motor**: Rust + **Tauri 2** (`src-tauri/`). Crates: `rayon`, `winreg`, `windows`, `regex`
- **Interfaz**: React 19 + TypeScript + Tailwind CSS 4 + Zustand, con Vite (`src/`)

Hasta la v1.3 fue Electron. El código anterior está en el historial de git (tag `v1.3.0`).

## Estructura

```
src-tauri/
├── tauri.conf.json          # Ventana sin marco, CSP, protocolo de imágenes locales
├── capabilities/            # Permisos de la ventana
├── examples/escanear.rs     # Escaneo desde la consola, sin ventana
└── src/
    ├── lib.rs               # Comandos que llama la interfaz
    ├── scan.rs              # Orquesta el escaneo, progreso y duplicados
    ├── job.rs               # La búsqueda en marcha: una a la vez, y detenerla no espera a los hilos
    ├── scanners/            # Una fuente por archivo; la lista está en mod.rs (SOURCES)
    ├── walk.rs              # Medición de carpetas en paralelo y análisis completo
    ├── control.rs           # Pausa y cancelación cooperativas
    ├── disks.rs             # Unidades, y cuáles son discos de verdad
    ├── registry.rs          # Registro de Windows, programas instalados y juegos que Windows ha visto abrirse
    ├── icons.rs             # Icono de los juegos sin portada, sacado de su .exe
    ├── cleanup.rs           # Restos de juegos desinstalados, cachés y papelera (solo informa)
    ├── leftovers.rs         # Restos de Epic, Xbox, EA, Ubisoft, GOG y Battle.net
    ├── others.rs            # Desglose de «Otros archivos» de un disco
    ├── changes.rs           # Qué ha cambiado entre dos búsquedas
    ├── requirements.rs      # Si un juego necesita SSD, según la tienda de Steam
    ├── moves.rs             # Qué juegos conviene mover de disco
    ├── uninstall.rs         # Desinstalar y abrir carpetas
    ├── storage.rs           # Ajustes y último resultado
    ├── paths.rs             # Normalización y comparación de rutas
    ├── vdf.rs               # Formato de los archivos de Steam
    └── types.rs             # Tipos compartidos con la interfaz
src/
├── lib/                     # api.ts (puente con Rust), store.ts, types.ts, format.ts
├── views/                   # Home, Library, Space (liberar espacio), Settings
└── ui/                      # TopBar, ScanPanel, Disk (estante), Cover, UninstallDialog...
```

## Comandos

- `npm run dev`: app con recarga en vivo
- `npm test`: pruebas de Rust
- `npm run typecheck`: `vite build` no comprueba tipos
- `npm run build`: solo el `.exe`. No usar `cargo build --release` a secas: ese `.exe` apunta al servidor de desarrollo
- `powershell -ExecutionPolicy Bypass -File scripts/pack-win.ps1`: `.exe` en `dist/` y `.zip` de release
- `cargo run --release --example escanear -- --todo` (en `src-tauri`): escaneo en JSON, útil para comparar resultados

## Notas importantes

- `src/lib/types.ts` es el espejo manual de `src-tauri/src/types.rs`: se cambian a la vez. Si cambia `ScanResults`, subir `SCAN_RESULTS_VERSION`
- Los datos van en `%APPDATA%/gamevault-scanner` (`settings.json`, `cache.json`), no en la carpeta por defecto de Tauri, para conservar los ajustes de la v1
- Medir carpetas: en Windows `read_dir` ya trae el tamaño de cada archivo, así que basta una llamada por carpeta. No añadir un `stat` por archivo
- Los junctions no se siguen al recorrer, pero sí si son la raíz pedida: los juegos de Xbox figuran en `C:\Program Files\WindowsApps` y suelen estar en otro disco
- Al detener, `job.rs` libera la ventana en el acto. Los hilos que esperan a Windows acaban solos, por eso cada búsqueda lleva su propio `ScanControl`: no reutilizarlo
- Imágenes de Steam: `cover` es la vertical, para listas, y `hero` la panorámica, para los huecos anchos del estante. Las de Xbox son logos cuadrados
- Workshop: Steam lo guarda fuera del juego (`steamapps\workshop\content\<appid>`) y anota su tamaño en `appworkshop_<appid>.acf`. Va sumado en `sizeBytes`
- Tamaño de los juegos de Steam: se mide la carpeta. `SizeOnDisk` del manifiesto no cuenta lo que el juego descarga por su cuenta (Master Duel: 0,4 GB anotados, 12,7 reales)
- Restos de Steam: carpetas de `common` que ningún manifiesto nombra, herramientas incluidas. Con un solo manifiesto ilegible se omite la biblioteca entera. Pueden tener mods o partidas: el texto nunca debe darlos por basura
- Restos de las demás tiendas (`leftovers.rs`): una carpeta con la marca de la tienda que ninguna tienda conoce. Si no se puede leer la lista entera de una, no se señala nada suyo. En `XboxGames\GameSave` están las partidas, y Windows puede no decir la ruta de un paquete instalado
- Epic Games Launcher 2 (finales de 2026) guarda sus juegos en `%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl` y vacía los `.item` del antiguo. Se leen los dos. El nuevo sí dice cuándo se jugó
- `anterior.json` es la búsqueda con la que se compara. Solo se renueva si la última tiene más de 12 horas: buscar dos veces seguidas no debe borrar los cambios
- La app no usa Internet salvo `requirements.rs`, y solo con `checkRequirements` encendido. Cualquier otra consulta necesita su propio permiso
- Mover juegos: solo sale de un SSD el que se sabe que no lo pide. Lo desconocido se dice, no se supone. DirectStorage no sirve como señal: lo llevan juegos pequeños de Unity
- `find_cleanup` va aparte de la búsqueda y no se guarda: una carpeta Temp descuidada tarda más que todos los juegos juntos
- Orden de búsqueda: primero las tiendas y al final `scanners/known.rs`, que solo añade lo que nadie ha visto. Con una tienda apagada la recorre sin medir, para que sus juegos no se cuelen como «Otra»
- Carpeta de un programa: si el instalador no la escribe, se deduce (`declared: false`) y se descarta cuando dos programas la comparten
- Minecraft: TLauncher registra `.minecraft` como suya. Nunca ejecutar un desinstalador sobre esas carpetas (`DATA_ID`): dentro están los mundos
- Carpetas del usuario: con `known_folder`, no con `USERPROFILE\Desktop`. OneDrive mueve el Escritorio
- `settings.json` tiene copia (`settings.copia.json`). Si se daña, se recupera sola y se avisa
- Los ajustes se guardan en cola (`saving` en `store.ts`): dos escrituras a la vez corrompían `settings.json`
- Alto contraste de Windows (`forced-colors`): anula fondos y sombras. Los estados que solo se marquen así necesitan su regla al final de `index.css`
- Google Drive se anuncia como disco fijo. `disks.rs` lo detecta para que el análisis completo no recorra la nube
- Desinstalar: nunca usar la entrada del registro de una carpeta superior, porque ejecutaría el desinstalador de otro programa
- La interpretación de cada formato va en funciones puras con pruebas: es la única cobertura de las tiendas que no estén instaladas
- Diseño: sobrio y claro, sin estética "gamer". Textos en español, en minúscula de frase. Colores en `src/index.css` con `light-dark()`. Las superficies se nombran por altura (`sunken`, `bg`, `raised`, `chosen`): en oscuro, lo más cercano es más claro. Texto con contraste 4,5 o más en los dos temas
- GitHub: https://github.com/Enryuuh/GameVaultScanner
