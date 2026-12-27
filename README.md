# GameVault Scanner

Encuentra los videojuegos instalados en tu PC y te dice **dónde están**, **cuánto ocupan** y **de qué tienda son**.

## Qué hace

- **Busca en todas partes**: Steam, Epic Games, Xbox / Microsoft Store, EA App, Ubisoft Connect, Battle.net, GOG, 28 emuladores (RetroArch, Dolphin, PCSX2, DuckStation, Azahar, Eden...), Minecraft con sus modpacks (CurseForge, Modrinth, Prism...) y juegos con instalador propio o sin él (Riot, Rockstar, Roblox...)
- **Un estante por disco**: las portadas de tus juegos, cada una tan ancha como lo que ocupa. Si quieres saber qué más hay en el disco, la app lo recorre y lo desglosa: hibernación, memoria virtual, Windows y las carpetas que más ocupan
- **Qué ha cambiado**: qué juegos son nuevos, cuáles han crecido y cuánto ha aumentado el resto de cada disco desde la búsqueda anterior
- **Liberar espacio**: juegos que tienes instalados en dos tiendas, restos de juegos que su tienda ya no tiene instalados, cachés que se acumulan (sombreadores, npm, pip, descargas de NVIDIA...), temporales, la papelera y juegos grandes que llevas más de seis meses sin abrir. La app los señala y abre la carpeta: borrar lo decides tú
- **Cada juego en su disco**: si tienes un SSD y un disco duro, te dice cuáles conviene mover. Los que necesitan SSD, según sus requisitos en Steam, nunca se sugieren para el disco duro; de los que no hay datos, lo avisa
- **Biblioteca** con búsqueda, filtros por tienda, disco y tamaño, y exportación a CSV o JSON. Marca varios juegos para ver cuánto suman y cuánto te quedaría libre sin ellos
- **Desinstalar** con el desinstalador oficial de cada juego. La app nunca borra carpetas por su cuenta
- **Workshop incluido**: el contenido de Steam Workshop cuenta en el tamaño de cada juego, y se ve cuánto es
- **Análisis completo** (cuando quieras): un árbol con las carpetas y archivos que más ocupan, sean o no juegos. El resultado se conserva hasta que lo repitas
- **Tema claro y oscuro**, según Windows o a tu elección
- **Teclado**: `Ctrl+F` para filtrar la biblioteca y `F5` para volver a buscar

## Descarga

1. Ve a la **[última versión](https://github.com/Enryuuh/GameVaultScanner/releases/latest)**
2. Descarga el `.zip` que aparece en **Assets**
3. Descomprímelo donde quieras y abre `GameVault Scanner.exe`

Es un único archivo, sin instalador.

**Requisitos**: Windows 10 u 11 de 64 bits. Usa WebView2, que viene con Windows 11 y con Windows 10 actualizado. Si falta, se descarga desde [la página de Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/).

Para quitar la app, borra el archivo. Sus datos están en `%APPDATA%\gamevault-scanner` y `%LOCALAPPDATA%\com.gamevault-scanner.app`.

### Aviso de Windows SmartScreen

La primera vez, Windows puede mostrar **"Windows protegió su PC"**, porque la app no tiene firma de código. Pulsa **Más información** y luego **Ejecutar de todas formas**.

## Cómo funciona

El motor está escrito en Rust. Lee los archivos de cada tienda y el registro de Windows directamente, y mide las carpetas en paralelo con la API de archivos del sistema, sin lanzar PowerShell ni otros procesos.

La interfaz (React) vive dentro del mismo `.exe` gracias a [Tauri](https://tauri.app).

Funciona sin conexión. Solo consulta Internet si se lo permites en **Liberar espacio**, para mirar en la tienda de Steam qué juegos necesitan SSD: envía el número o el nombre de cada juego, y nada más. Se apaga en **Ajustes > Internet**.

Qué cuenta como juego:

- **Xbox / Microsoft Store**: los paquetes con `MicrosoftGame.config` o que usan Xbox Live. Un juego UWP antiguo sin Xbox Live no aparecerá
- **Fuera de tiendas**: programas de editoras de juegos conocidas, o cuya carpeta contiene un motor de juego (Unity, Unreal, Godot, GameMaker, RPG Maker...)
- **Sin instalador**: los juegos que Windows ha visto abrirse, según la lista de su barra de juegos. Uno portable que nunca hayas abierto no aparecerá
- Si falta alguno, añade su carpeta en **Ajustes > Carpetas propias**

## Desarrollo

Necesitas Node.js 20 o posterior, [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio.

```bash
npm install
npm run dev         # abre la app con recarga en vivo
npm test            # pruebas del motor
npm run typecheck   # tipos de la interfaz
```

Para generar el `.exe` y el `.zip`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/pack-win.ps1
```

## Licencia

MIT. Ver [LICENSE](LICENSE).

Hecho por [Enryuuh](https://github.com/Enryuuh)
