"""Parakeet (el motor propio de Scrawl) dentro del fork, sobre COPIAS de las 5 capturas del oro.

Como medida/pr110.py del vigía, pero con el exe del repo y variables de entorno:
  base      : camino de upstream (speech_islands, language=en)  -> como el oficial
  plan-es   : el de por defecto del fork (todo el audio en pedazos del PR #110, language=es)
  plan-en   : el plan con language=en ; plan-auto: el plan sin idioma
  islas-es  : speech_islands con language=es
Los WAV salen de D:/mirror-brain-frio/voces-scrawl (las capturas reales ya no tienen audio.wav).
Uso: python parakeet_oro.py <scrawl.exe> <carpeta salida> [variantes...]
"""
import json, os, glob, shutil, subprocess, sys, time

EXE, OUT = sys.argv[1], sys.argv[2]
CAP = os.path.join(os.environ['LOCALAPPDATA'], 'Scrawl', 'captures')
FRIO = 'D:/mirror-brain-frio/voces-scrawl'
ORO = sorted(os.path.basename(f)[:-4] for f in glob.glob(
    'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz/medida/oro/*.txt'))
VARIANTES = {  # Whisper apagado en todas: se mide solo el motor propio de Scrawl.
    'fork-pk-base': {'SCRAWL_WHISPER': '0', 'SCRAWL_PARAKEET_ISLAS': '1', 'SCRAWL_PARAKEET_LANG': 'en'},
    'fork-pk-plan-en': {'SCRAWL_WHISPER': '0', 'SCRAWL_PARAKEET_LANG': 'en'},
    'fork-pk-plan-es': {'SCRAWL_WHISPER': '0'},
    'fork-pk-plan-auto': {'SCRAWL_WHISPER': '0', 'SCRAWL_PARAKEET_LANG': 'auto'},
    'fork-pk-islas-es': {'SCRAWL_WHISPER': '0', 'SCRAWL_PARAKEET_ISLAS': '1'},
    'fork-whisper': {},  # el camino por defecto del fork: Whisper adentro
}


def a_formato(tr):
    """Segmentos con sus palabras, cada palabra en UN solo segmento (el de t0 más cercano). Antes se
    repartían por ventana de ±20 ms y una palabra en el borde de dos segmentos contaba doble."""
    segs = [{'t0': s['t0'], 't1': s['t1'], 'text': s['text'], 'words': []} for s in tr.get('segments', [])]
    for w in tr.get('words', []):
        if not segs:
            break
        dentro = [s for s in segs if s['t0'] - 20 <= w['t0'] <= s['t1'] + 20]
        s = min(dentro or segs, key=lambda s: abs(w['t0'] - (s['t0'] + s['t1']) / 2))
        s['words'].append(w)
    return segs


for nombre in (sys.argv[3:] or list(VARIANTES)):
    env = dict(os.environ, **VARIANTES[nombre])
    for k in ('SCRAWL_AUDIO_FILE',):
        env.pop(k, None)
    res = {'nombre': nombre, 'modelo': 'parakeet-tdt-0.6b-v3-Q8_0 (Scrawl de Nacho) ' + json.dumps(VARIANTES[nombre]),
           'device': 'cpu', 'bundles': {}}
    for n in ORO:
        b = f'{CAP}/{n}.scrawl'
        dst = f'{OUT}/copias/{nombre}-{n}.scrawl'
        if os.path.exists(dst):
            shutil.rmtree(dst)
        os.makedirs(dst)
        shutil.copy(b + '/scrawl.json.orig', dst + '/scrawl.json')
        shutil.copy(b + '/summary.md.orig', dst + '/summary.md')
        shutil.copy(f'{FRIO}/{n}.scrawl/audio.wav', dst + '/audio.wav')
        dur = json.load(open(dst + '/scrawl.json', encoding='utf-8'))['durationMs'] / 1000
        t0 = time.time()
        r = subprocess.run([EXE, 'retranscribe', dst], capture_output=True, text=True, encoding='utf-8',
                           errors='replace', env=env, cwd=os.path.dirname(EXE))
        dt = round(time.time() - t0, 1)
        if r.returncode:
            print(nombre, n, 'ERROR', r.returncode, r.stderr[-600:], flush=True)
            continue
        tr = json.load(open(dst + '/scrawl.json', encoding='utf-8'))['transcript']
        res['bundles'][n] = {'audio_s': dur, 'proc_s': dt, 'segments': a_formato(tr), 'text': tr['text'],
                             'source': tr.get('source')}
        print(nombre, n, tr.get('source'), len(tr.get('words', [])), 'palabras', dt, 's |', tr['text'][:100], flush=True)
    json.dump(res, open(f'{OUT}/{nombre}.json', 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
print('FIN')
