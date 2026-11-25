"""Prueba del aviso de micrófono en la píldora (Scrawl de Nacho).

Arranca el exe con SCRAWL_AUDIO_FILE=<wav> (el WAV entra como micrófono, en tiempo real) y
SCRAWL_CAPTURES_DIR=<salida>/capturas, aprieta Alt+Shift+S, saca capturas de pantalla en los
segundos pedidos, corta con el mismo atajo y espera el bundle.
  --ver   pone SCRAWL_SHOW_OWN_WINDOWS=1: la píldora SALE en las capturas (para mirarla).
  sin --ver la píldora está excluida de la captura: no tiene que salir ni en las capturas de
  pantalla ni en recording.mp4.
Uso: python aviso_mic.py <scrawl.exe> <wav> <salida> <seg_total> <t1,t2,...> [--ver]
Escribe <salida>/registro.json (capturas, líneas del log del micrófono, bundle).
"""
import ctypes, ctypes.wintypes as wt, json, os, subprocess, sys, time
from PIL import ImageGrab

EXE, WAV, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
DUR = float(sys.argv[4])
TIEMPOS = [float(x) for x in sys.argv[5].split(',')]
VER = '--ver' in sys.argv
LOG = os.path.join(os.environ['LOCALAPPDATA'], 'Scrawl', 'Logs', 'scrawl.log')
CAPS = os.path.join(OUT, 'capturas')
os.makedirs(CAPS, exist_ok=True)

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

def matar():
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
        time.sleep(0.2)
    raise TimeoutError(f'no apareció «{texto}» en {tope} s')

matar()
antes = set(os.listdir(CAPS))
pos = os.path.getsize(LOG)
env = dict(os.environ, SCRAWL_AUDIO_FILE=WAV, SCRAWL_CAPTURES_DIR=CAPS)
if VER:
    env['SCRAWL_SHOW_OWN_WINDOWS'] = '1'
p = subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env)
esperar(pos, 'input hooks: keyboard live', 60)
time.sleep(1.0)
pos_rec = os.path.getsize(LOG)
atajo()
esperar(pos_rec, 'start_recording_with_target', 15)
t0 = time.time()
registro = {'exe': EXE, 'wav': WAV, 'ver': VER, 'capturas': []}
for i, t in enumerate(TIEMPOS, 1):
    time.sleep(max(0.0, t - (time.time() - t0)))
    img = ImageGrab.grab(all_screens=True)
    nombre = f'pantalla-{i:02d}-{t:.1f}s.png'
    img.save(os.path.join(OUT, nombre))
    w, h = img.size
    img.crop((w // 2 - 420, 0, w // 2 + 420, 110)).save(os.path.join(OUT, 'pildora-' + nombre))
    registro['capturas'].append({'t': round(time.time() - t0, 2), 'archivo': nombre})
time.sleep(max(0.0, DUR - (time.time() - t0)))
t_corte = time.time()
atajo()
s = esperar(pos_rec, 'finish timings', 900)
registro['cierre_s'] = round(time.time() - t_corte, 1)
time.sleep(2)
nuevos = [d for d in os.listdir(CAPS) if d not in antes and d.endswith('.scrawl')]
registro['bundle'] = os.path.join(CAPS, nuevos[0]) if nuevos else None
registro['log'] = [l for l in log_desde(pos_rec).splitlines()
                   if any(k in l for k in ('Micrófono', 'Microphone', 'Whisper', 'finish timings', 'Handy'))]
matar()
json.dump(registro, open(os.path.join(OUT, 'registro.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
print(json.dumps(registro, ensure_ascii=False, indent=1)[:2500])
