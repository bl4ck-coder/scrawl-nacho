# ESTADO · Scrawl de Nacho (para retomar si se corta)

Rama `nacho` (v0.3.14 + origin/main al 25/11), versión `0.3.14-nacho.2`.
- Compilar: `compilar.cmd`.
- Probar: `probar.cmd <filtro> [--ignored]` (salida en `C:\Users\nachi\AppData\Local\hermes\cache\scratch\scn\test.*`).
- Instalar: `instalar.ps1 -SinArrancar`.
- Lo medido está en **INFORME.md**.

## Hecho
- [x] Toolchain:
  - Rust 1.100 (rustup, usuario).
  - Windows SDK con xwin en `C:\Users\nachi\Apps\winsdk\xwin`.
  - rc.exe en `...\winsdk\rc` y fxc.exe propio en `...\winsdk\fxc` (fuente: `tools/fxc-shim`).
  - transcribe-cpp 0.4.2 sin CMake (`native/transcribe-0.4.2`).
- [x] Motor de Scrawl: por defecto le pasa todo el audio en pedazos (PR #110, `src/speech_plan.rs`) y pide «es». Sobre el oro da 2,5 %.
- [x] Whisper adentro al cortar (`src/win/whisper.rs`, `whisper/transcribir.py`, con el venv del vigía). Da 1,1 %. Si falla o se pasa del tope, queda el motor de Scrawl.
- [x] Aviso «No te escucho: revisá la vincha» y medidor en la píldora.
  - Probado con silencio, con voz y con silencio seguido de voz.
  - No sale en las capturas de pantalla ni en el video.
- [x] Handy apagado por defecto: `SCRAWL_HANDY=1` lo prende. El código sigue en `src/handy/`.
- [x] Sin aviso de actualizaciones. Instalado en `Apps\Scrawl-nacho`, con `usar-nacho.ps1` y `volver-al-oficial.ps1`.
- [x] Upstream: traídos 8cbb96b y e389188.
- [x] Pruebas: 463 pasan.
- [x] Vigía: el filtro saca solo alucinaciones enteras y hay un resguardo para el texto de Handy. Probado y reiniciado.
- [x] Quedó corriendo el OFICIAL (`volver-al-oficial.ps1`).

## Falta
- [ ] La prueba con el micrófono real de Nacho. Los pasos están en INFORME.md, «Qué falta».
- [ ] Comprobar que el fork arranque solo al iniciar sesión (no reinicié la PC).
- [ ] Medir el cierre en CPU dentro de la app.
