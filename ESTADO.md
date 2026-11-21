# ESTADO · Scrawl de Nacho (para retomar si se corta)

Rama `nacho` desde `v0.3.14`. Se compila con `compilar.cmd` (release) y se prueba con
`probar.cmd <filtro> [--ignored]` (salida en `C:\Users\nachi\AppData\Local\hermes\cache\scratch\scn\test.*`).

## Hecho
- [x] Rust 1.100 (rustup, usuario). Windows SDK con xwin en `C:\Users\nachi\Apps\winsdk\xwin`,
      rc.exe en `...\winsdk\rc`, fxc.exe propio en `...\winsdk\fxc` (fuente: `tools/fxc-shim`).
- [x] transcribe-cpp 0.4.2 (la de Handy) sin CMake: `native/transcribe-0.4.2` (DLL de voz-local).
- [x] Compila la base y la versión con Handy (`0.3.14-nacho.1`).
- [x] `src/handy/`: ajustes de Handy, texto (port de text.rs), vivo (stream de 512), overlay.
- [x] `SCRAWL_AUDIO_FILE=<wav>` mete un WAV como micrófono, en tiempo real.

## Falta
- [ ] Pruebas 1-7 (ver INFORME.md cuando esté).
- [ ] Neutralizar el chequeo de actualizaciones.
- [ ] Instalar en `C:\Users\nachi\Apps\Scrawl-nacho`, `volver-al-oficial.ps1`, arranque.
- [ ] INFORME.md, commits.
