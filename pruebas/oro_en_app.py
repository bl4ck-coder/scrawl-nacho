"""Pasa el audio de las 5 capturas del oro por Scrawl (el fork) como si fuera el micrófono.

Por cada captura: arranca el exe con SCRAWL_AUDIO_FILE=<copia del wav>, SCRAWL_CAPTURES_DIR=<carpeta
aparte> y SCRAWL_HANDY_TRAZA=1; espera a que los atajos estén vivos (línea nueva del log), aprieta
Alt+Shift+S, espera lo que dura el audio + 2 s, vuelve a apretar, espera el bundle y cierra el exe.
Las capturas reales de Nacho no se tocan: los WAV se leen de D:/mirror-brain-frio/voces-scrawl.
Uso: python oro_en_app.py <scrawl.exe> <carpeta salida> [nombre]
Escribe <salida>/<nombre>.json en el formato de medir.py (bundles -> segments con words).
"""
import ctypes, ctypes.wintypes as wt, glob, json, os, shutil, subprocess, sys, time, wave

EXE, OUT = sys.argv[1], sys.argv[2]
NOMBRE = sys.argv[3] if len(sys.argv) > 3 else 'fork-app'
ORO = sorted(os.path.basename(f)[:-4] for f in glob.glob(
    'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz/medida/oro/*.txt'))
FRIO = 'D:/mirror-brain-frio/voces-scrawl'
LOG = os.path.join(os.environ['LOCALAPPDATA'], 'Scrawl', 'Logs', 'scrawl.log')
CAPS = os.path.join(OUT, 'capturas')
WAVS = os.path.join(OUT, 'wavs')
os.makedirs(CAPS, exist_ok=True); os.makedirs(WAVS, exist_ok=True)

user32 = ctypes.WinDLL('user32', use_last_error=True)
class KI(ctypes.Structure):
    _fields_ = [('wVk', wt.WORD), ('wScan', wt.WORD), ('dwFlags', wt.DWORD), ('time', wt.DWORD),
                ('dwExtraInfo', ctypes.c_size_t)]
class INP(ctypes.Structure):
    class _U(ctypes.Union):
        _fields_ = [('ki', KI), ('pad', ctypes.c_byte * 32)]
    _anonymous_ = ('u',)
    _fields_ = [('type', wt.DWORD), ('u', _U)]
def tecla(vk, up=False):
    i = INP(type=1); i.ki = KI(vk, 0, 2 if up else 0, 0, 0)
    user32.SendInput(1, ctypes.byref(i), ctypes.sizeof(i))
def atajo():
    for v in (0x12, 0x10, 0x53): tecla(v); time.sleep(0.03)
    for v in (0x53, 0x10, 0x12): tecla(v, True); time.sleep(0.03)

def matar_scrawl():
    subprocess.run(['powershell', '-NoProfile', '-Command',
                    "Get-CimInstance Win32_Process -Filter \"Name='scrawl.exe'\" | "
                    "ForEach-Object { Stop-Process -Id $_.ProcessId -Force }"], capture_output=True)
    time.sleep(1.0)

def log_desde(pos):
    with open(LOG, 'rb') as f:
        f.seek(pos); return f.read().decode('utf-8', 'replace')

def esperar(pos, texto, tope):
    fin = time.time() + tope
    while time.time() < fin:
        s = log_desde(pos)
        if texto in s:
            return s
        time.sleep(0.25)
    raise TimeoutError(f'no apareció «{texto}» en {tope} s')

res = {'nombre': NOMBRE, 'modelo': 'handy nemotron (Scrawl de Nacho, en la app)', 'device': 'vulkan', 'bundles': {}}
tiempos = {}
for b in ORO:
    src = f'{FRIO}/{b}.scrawl/audio.wav'
    wav = os.path.join(WAVS, b + '.wav'); shutil.copy(src, wav)
    w = wave.open(wav); dur = w.getnframes() / w.getframerate(); w.close()
    matar_scrawl()
    antes = set(os.listdir(CAPS))
    pos = os.path.getsize(LOG)
    env = dict(os.environ, SCRAWL_AUDIO_FILE=wav, SCRAWL_CAPTURES_DIR=CAPS, SCRAWL_HANDY_TRAZA='1')
    p = subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env)
    esperar(pos, 'input hooks: keyboard live', 60)
    time.sleep(1.0)
    pos_rec = os.path.getsize(LOG)
    t_ini = int(time.time() * 1000)
    atajo()
    esperar(pos_rec, 'start_recording_with_target', 15)
    time.sleep(dur + 2.0)
    atajo()
    s = esperar(pos_rec, 'finish timings', 300)
    time.sleep(3)
    nuevos = [d for d in os.listdir(CAPS) if d not in antes and d.endswith('.scrawl')]
    assert len(nuevos) == 1, nuevos
    bund = os.path.join(CAPS, nuevos[0])
    for _ in range(60):
        if os.path.isfile(bund + '/scrawl.json'): break
        time.sleep(1)
    tr = json.load(open(bund + '/scrawl.json', encoding='utf-8'))['transcript']
    lineas = [l for l in log_desde(pos_rec).splitlines() if 'Handy:' in l and 'vivo t=' not in l or 'finish timings' in l]
    tiempos[b] = {'desde_ms': t_ini, 'bundle': nuevos[0], 'log': lineas, 'audio_s': round(dur, 1)}
    res['bundles'][b] = {'audio_s': round(dur, 1), 'proc_s': None, 'source': tr.get('source'),
                         'segments': [{'t0': 0, 't1': int(dur * 1000), 'text': tr.get('text', ''),
                                       'words': tr.get('words', [])}]}
    print(b, round(dur, 1), 's', tr.get('source'), len(tr.get('words', [])), 'palabras', flush=True)
    for l in lineas: print('   ', l[:200], flush=True)
    json.dump(res, open(os.path.join(OUT, NOMBRE + '.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
    json.dump(tiempos, open(os.path.join(OUT, NOMBRE + '-tiempos.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
matar_scrawl()
print('FIN', NOMBRE)
