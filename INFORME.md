VEREDICTO: Scrawl de Nacho (0.3.14-nacho.2) es más fiel que el oficial, y la diferencia está medida. Con tu voz, la captura sale con **1,1 % de errores** apenas cortás: es el mismo nivel del vigía, contra **60,1 %** del oficial. Si Whisper falla, el motor propio arreglado da **2,5 %**. Lo que corre todos los días sigue siendo el **oficial**: cambiarlo lo decidís vos. Falta la prueba con tu micrófono real.

# INFORME · Scrawl de Nacho, 25/11

Rama `nacho` de `C:/Users/nachi/Projects/scrawl-nacho`. Se instala en `C:\Users\nachi\Apps\Scrawl-nacho`, al lado del oficial, sin tocarlo.

## 1. Fidelidad sobre tu voz (oro: 5 capturas, 11,9 min, 906 palabras)

Lo medí con `herramientas/voz/medida/medir.py` **sin cambios**: `pruebas/medir_fid.py` solo le cambia la carpeta. Corrí todo sobre copias de los audios, que salen de `D:/mirror-brain-frio/voces-scrawl`.

| variante | errores/palabra | inglés/min | palabras de diseño | «esta» vs marca (mediana · ≤1,5 s) | s por min de audio |
|---|---|---|---|---|---|
| **Fork, camino por defecto: Whisper adentro** (`retranscribe` del exe instalado) | **1,1 %** | 0 | 66/72 | 0,88 s · 25/35 | 5,8 (GPU) |
| `whisper/transcribir.py` solo (lo que llama el fork) | 1,1 % | 0 | 66/72 | 0,88 s · 25/35 | 6,1 (GPU) |
| Vigía (referencia, 17/11) | 0,9 % | 0 | 66/72 | 0,88 s · 25/35 | 21,7 |
| PR #110 compilado por su CI (referencia) | 2,3 % | 0 | 64/72 | 1,06 s · 22/35 | 6,5 |
| **Motor de Scrawl del fork, plan PR #110, idioma «es»** (respaldo por defecto) | **2,5 %** | 0 | 64/72 | 1,07 s · 21/34 | 19,9 (CPU) |
| ídem, idioma «en» | 2,5 % | 0 | 64/72 | 1,07 s · 21/34 | 19,7 |
| ídem, sin idioma («auto») | 2,5 % | 0 | 64/72 | 1,07 s · 21/34 | 21,0 |
| whisper.cpp nativo (release b5907, turbo q8_0, vocabulario, VAD silero, CUDA) | 3,5 % | 0 | 71/72 | 1,34 s · 14/27 | 3,6 |
| ídem, sin VAD | 6,7 % | 0 | 67/72 | 1,71 s · 13/32 | 5,6 |
| Handy por Python (voz-local, referencia) | 4,6 % | 0 | 60/72 | 1,27 s · 19/33 | 12,0 |
| Motor de Scrawl del fork con `speech_islands` (como upstream), «en» | 61,0 % | 1,59 | 24/72 | 1,05 s · 19/27 | 2,0 |
| ídem con «es» | 61,0 % | 1,59 | 24/72 | 1,05 s · 19/27 | 1,8 |
| Scrawl oficial instalado (referencia) | 60,1 % | 1,68 | 25/72 | 1,05 s · 19/27 | 2,2 |

Qué se ve en la tabla:
- Lo que arregla el motor de Scrawl es darle **todo el audio**. El idioma no cambia nada: con el plan, «es», «en» y «auto» dieron el **mismo texto, palabra por palabra**. Con islas, «es» tampoco ayuda (61 %). Dejé «es» por defecto porque es lo que se pidió y no empeora nada.
- El fork da 2,5 % y el binario del PR 2,3 %. La diferencia es el modelo: el fork carga `parakeet-tdt-0.6b-v3-Q8_0`, que es el de Hex.
- **Whisper:** probé dos caminos antes de elegir.
  - (a) whisper.cpp nativo, con las DLL del release oficial y sin compilar: 3,5 % en el mejor caso. Además ubica peor el segundo («esta» a 1,34 s de la marca, contra 0,88 s).
  - (b) faster-whisper con el venv del vigía: 1,1 %.
  - Gana (b). transcribe.cpp queda descartado: no carga ggufs de Whisper con tiempos por palabra.
- La medición de la app daba 2,2 % al principio. El problema era el corredor: una palabra en el borde de dos segmentos contaba dos veces. Ya está corregido en `pruebas/parakeet_oro.py`, y ahí quedó el 1,1 %, igual al del script solo.

## 2. Cuánto tarda en cerrar la captura (Whisper adentro, GPU 1050 Ti)

Desde que se aprieta el atajo para cortar hasta `finish timings`. El audio entra por `SCRAWL_AUDIO_FILE`, que deja grabaciones con el largo exacto.

| grabación | transcribir | cierre total |
|---|---|---|
| 15 s | 8,2 s | 8,4 s |
| 1 min | 13,9 s | 14,2 s |
| 3 min | 20,4 s | 20,6 s |
| 10–12 s de silencio | 9,1 s | 9,4 s |

- Unos 6–7 s de cada cierre son cargar el modelo, que no queda en memoria para no ocupar la placa.
- En CPU, cuando la placa tiene menos de 1,3 GB libres, tarda unos 30–50 s por minuto de audio.
- **Tope:** 45 s más 0,9 s por cada segundo de audio, con un máximo de 15 min. Si se pasa, se corta Whisper y queda el texto del motor de Scrawl.
- Antes el cierre era inmediato y el texto bueno llegaba con el vigía, 20–50 s después. Ahora el texto bueno viene **en el momento del cierre**: no hay un rato con texto malo, y el portapapeles ya sale con el resumen bueno.

## 3. Aviso de micrófono en la píldora

Las capturas quedaron fuera del repo público porque muestran mi pantalla (están en `scratch/scn/aviso/`). Todas las revisé con visión.

- `silencio-visible.png` (WAV de silencio, píldora visible a propósito con `SCRAWL_SHOW_OWN_WINDOWS=1`):
  - A 1 s: reloj y 4 barritas grises, sin aviso.
  - A 3,5 s y a 7 s: barritas en ámbar y la pastilla ámbar «No te escucho: revisá la vincha». La píldora se agranda y no corta Cancel ni Finish.
- `voz-visible.png` (WAV con tu voz): nunca sale el aviso. Las barritas se prenden en verde (2–3 de 4).
- `silencio-luego-voz-visible.png` (4 s de silencio y después voz):
  - Sin aviso a 1 s, con aviso a 3,5 s, y desaparece a 5,5 s.
  - Según el log, el aviso salió a los 2,0 s y se fue a los 4,05 s, apenas llegó la voz.
- `exclusion.png`, en modo normal:
  - Arriba, la píldora con el aviso (captura de depuración).
  - Al medio, una captura de pantalla real tomada en el mismo segundo: no hay píldora.
  - Abajo, un cuadro de `recording.mp4` de esa grabación: tampoco hay píldora.
  - La píldora usa la misma exclusión que ya traía Scrawl para sus ventanas (`win::overlay::exclude_from_capture`, `WDA_EXCLUDEFROMCAPTURE`).
- **Regla del aviso:** sale si pasaron 2 s de audio y ninguna ventana de 50 ms superó −90 dBFS. Sale de nuevo solo si vuelve a pasar eso desde el arranque: una pausa después de hablar no lo dispara.
  - Tu vincha muteada da −180 dBFS, tu voz anda por −50 y los picos por −25.
  - **Barritas:** se prenden en −80, −60, −45 y −30 dBFS.

## Qué se arregló

1. **Motor de Scrawl, por defecto:** `speech_plan.rs` del PR #110 tal cual. Le pasa todo el audio, en pedazos de hasta 30 s cortados en silencios, sin `speech_islands`, y con idioma «es».
   - `SCRAWL_PARAKEET_ISLAS=1` vuelve al camino de upstream, solo para medir.
   - `SCRAWL_PARAKEET_LANG=en|auto` cambia el idioma.
2. **Whisper adentro:** `src/win/whisper.rs` + `whisper/transcribir.py`, que reusa `vigia_voz.transcribir` sin cambios.
   - Lo usan el cierre de cada grabación y `scrawl retranscribe`.
   - Usa la GPU si tiene 1,3 GB libres; si no, la CPU.
   - Deja `source: "whisper:large-v3-turbo"`, así el vigía saltea la captura y no la transcribe dos veces.
   - Las palabras van en ms con el mismo cero que marks y keyframes. Scrawl arma `keyframes[].said`, `summary.md` y el portapapeles con ese texto.
   - Si falla o se pasa del tope, queda el motor de Scrawl arreglado. Lo probé: sin python, y con un tope de 2 s; en los dos casos la captura se guardó con el texto de Parakeet.
   - `SCRAWL_WHISPER=0` lo apaga.
3. **Aviso de micrófono:** `audio::Medidor` lee el mismo buffer que se graba, y la píldora (`ui.rs`) muestra el medidor y el aviso.
4. **Handy, apagado por defecto:**
   - Sin `SCRAWL_HANDY=1` no se lee su configuración, no se carga su modelo y no se abre el overlay. Lo confirma el log: «Handy: no arranca (apagado…)».
   - Si se prende, su texto queda solo de respaldo, por si Whisper y el motor de Scrawl dan vacío.
   - No borré nada de su código.
5. **Vigía (`vigia_voz.py`):**
   - El filtro saca solo frases que son enteras una alucinación conocida.
   - Hay un resguardo que no pisa el texto de Handy si Whisper da menos de la mitad.
   - Lo probé en copias de `scrawl-1795222332509-3040` y `-1b30`: ahora dan 20 palabras («…cada titular, subtítulo, …»), no «¡Gracias!».
   - Las dos capturas reales se rehicieron con `--forzar` y conservan sus `.orig`.
   - El oro con el vigía nuevo da 1,1 % en GPU, el mismo nivel de antes.
   - El vigía se reinició; `vigia.log` muestra «vigía arrancó» a las 19:01:59.
6. **Upstream:** traje `8cbb96b` (arreglo de build) y `e389188` (solo macOS) con un merge sin conflictos. Compila y pasan las pruebas.
7. **Pruebas del repo:** `probar.cmd` da **463 pasadas, 0 fallidas** (6 ignoradas, que necesitan modelos o la PC real). Las nuevas cubren el medidor y el aviso, la lectura de la salida de Whisper, el tope y las barritas.

## Qué falta

- **La prueba con tu micrófono real.** No la pude hacer, porque la vincha venía grabando silencio.
  1. Cambiá al fork. En PowerShell:
     `powershell -ExecutionPolicy Bypass -File C:\Users\nachi\Apps\Scrawl-nacho\usar-nacho.ps1`
  2. Grabá 30 s hablando. Si la vincha está muteada, a los 2 s tiene que salir «No te escucho» en la píldora. Al cortar, la captura tiene que tener tu texto bueno (`transcript.source` = `whisper:large-v3-turbo`).
  3. Para volver al oficial:
     `powershell -ExecutionPolicy Bypass -File C:\Users\nachi\Apps\Scrawl-nacho\volver-al-oficial.ps1`
- `usar-nacho.ps1` crea un acceso en Inicio para que el fork arranque solo. Nunca reinicié la PC para comprobarlo.
- Un cierre con la GPU ocupada por otro programa, que fuerza la CPU (con 3 min de audio pueden ser 1,5–2,5 min de cierre), no lo medí dentro de la app.
- El texto en vivo con Handy prendido no se volvió a probar en esta ronda. Lo que vale es lo del 20/11, en `docs/RETOMA-2026-11-25.md`.

## Cómo se comprueba cada cosa

- **Fidelidad:**
  1. `python pruebas/parakeet_oro.py C:/Users/nachi/Apps/Scrawl-nacho/scrawl.exe <salida> fork-whisper fork-pk-plan-es`
  2. Copiá los `.json` a `scratch/scn/fid/out/`.
  3. `python pruebas/medir_fid.py fork-whisper fork-pk-plan-es`
- **whisper.cpp:** `pruebas/wcpp_oro.py` (necesita el zip del release y el modelo en `scratch/scn/wcpp`).
- **Aviso y tiempos de cierre:** `python pruebas/aviso_mic.py <exe> <wav> <salida> <segundos> <t1,t2,…> [--ver]`.
  - Con `--ver` la píldora sale en las capturas; sin `--ver` no debe salir.
  - Mirá `pildora-*.png`, `registro.json` (con `cierre_s`) y el log.
- **Vigía:** `pruebas/prueba_vigia.py`, con el python del venv. Trabaja sobre copias.
- **Pruebas:** `probar.cmd` (salida en `scratch/scn/test.out`). Compilar: `compilar.cmd`. Instalar: `instalar.ps1 -SinArrancar`.

## Para la próxima versión de upstream

1. `git fetch origin`
2. `git merge origin/main` en `nacho`. Los cambios propios están en `src/win/{speech,whisper,helper}.rs`, `src/speech_plan.rs`, `src/audio.rs`, `src/transcribe.rs`, `src/ui.rs` (medidor) y `src/handy/`.
3. `compilar.cmd`
4. `probar.cmd`
5. `instalar.ps1 -SinArrancar`
6. Volvé a medir con `parakeet_oro.py`.
7. Si upstream acepta el PR #110, `speech_plan.rs` va a entrar solo: en ese caso, quedate con su versión.
