"""Prueba en vivo: dispara la grabación con el atajo real (SendInput Alt+Shift+S), saca capturas de
pantalla cada 1 s mientras suena el WAV (SCRAWL_AUDIO_FILE), corta con el mismo atajo y anota en qué
segundo apareció cada palabra en el overlay (leyendo el log no alcanza: se mira el título de la
ventana del overlay no; se usan las capturas). Uso: python en_vivo.py <carpeta> <segundos>
"""
import ctypes, ctypes.wintypes as wt, sys, time, os, json
from PIL import ImageGrab

out, dur = sys.argv[1], float(sys.argv[2])
os.makedirs(out, exist_ok=True)
user32 = ctypes.WinDLL('user32', use_last_error=True)
INPUT_KEYBOARD, KEYUP = 1, 2
VK_MENU, VK_SHIFT, VK_S = 0x12, 0x10, 0x53

class KI(ctypes.Structure):
    _fields_ = [('wVk', wt.WORD), ('wScan', wt.WORD), ('dwFlags', wt.DWORD), ('time', wt.DWORD),
                ('dwExtraInfo', ctypes.c_size_t)]
class INP(ctypes.Structure):
    class _U(ctypes.Union):
        _fields_ = [('ki', KI), ('pad', ctypes.c_byte * 32)]
    _anonymous_ = ('u',)
    _fields_ = [('type', wt.DWORD), ('u', _U)]

def tecla(vk, up=False):
    i = INP(type=INPUT_KEYBOARD); i.ki = KI(vk, 0, KEYUP if up else 0, 0, 0)
    user32.SendInput(1, ctypes.byref(i), ctypes.sizeof(i))

def atajo():
    for v in (VK_MENU, VK_SHIFT, VK_S): tecla(v); time.sleep(0.03)
    for v in (VK_S, VK_SHIFT, VK_MENU): tecla(v, True); time.sleep(0.03)

def ventana_overlay():
    h = user32.FindWindowW('ScrawlNachoHandyLive', None)
    if not h: return None
    aff = wt.DWORD(); user32.GetWindowDisplayAffinity(h, ctypes.byref(aff))
    r = wt.RECT(); user32.GetWindowRect(h, ctypes.byref(r))
    return {'hwnd': h, 'visible': bool(user32.IsWindowVisible(h)), 'affinity': aff.value,
            'rect': [r.left, r.top, r.right, r.bottom]}

log = []
t0 = time.time()
atajo()
log.append({'t': 0, 'ev': 'atajo inicio'})
i = 0
while time.time() - t0 < dur:
    time.sleep(max(0, (i + 1) - (time.time() - t0)))
    i += 1
    t = round(time.time() - t0, 2)
    img = ImageGrab.grab(all_screens=True)
    img.save(f'{out}/pantalla-{i:02d}.png')
    log.append({'t': t, 'ev': 'captura', 'archivo': f'pantalla-{i:02d}.png', 'overlay': ventana_overlay()})
atajo()
log.append({'t': round(time.time() - t0, 2), 'ev': 'atajo fin'})
time.sleep(1.5)
log.append({'t': round(time.time() - t0, 2), 'ev': 'despues', 'overlay': ventana_overlay()})
json.dump(log, open(f'{out}/registro.json', 'w'), indent=1)
print(json.dumps(log[1], indent=0)[:400])
print('fin', log[-2:])
