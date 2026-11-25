"""Parakeet (el motor propio de Scrawl) dentro del fork, sobre COPIAS de las 5 capturas del oro.

Como medida/pr110.py del vigía, pero con el exe del repo y variables de entorno:
  base      : camino de siempre (speech_islands, language=en)            -> como el oficial
  plan-en   : SCRAWL_PARAKEET_PLAN=1 (todo el audio, pedazos del PR #110), language=en
  plan-es   : SCRAWL_PARAKEET_PLAN=1 + SCRAWL_PARAKEET_LANG=es
  islas-es  : speech_islands + SCRAWL_PARAKEET_LANG=es
Los WAV salen de D:/mirror-brain-frio/voces-scrawl (las capturas reales ya no tienen audio.wav).
Uso: python parakeet_oro.py <scrawl.exe> <carpeta salida> [variantes...]
"""
import json, os, glob, shutil, subprocess, sys, time

EXE, OUT = sys.argv[1], sys.argv[2]
CAP = os.path.join(os.environ['LOCALAPPDATA'], 'Scrawl', 'captures')
FRIO = 'D:/mirror-brain-frio/voces-scrawl'
ORO = sorted(os.path.basename(f)[:-4] for f in glob.glob(
    'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz/medida/oro/*.txt'))
VARIANTES = {
    'fork-pk-base': {},
    'fork-pk-plan-en': {'SCRAWL_PARAKEET_PLAN': '1'},
    'fork-pk-plan-es': {'SCRAWL_PARAKEET_PLAN': '1', 'SCRAWL_PARAKEET_LANG': 'es'},
    'fork-pk-islas-es': {'SCRAWL_PARAKEET_LANG': 'es'},
}


def a_formato(tr):
    segs = []
    for s in tr.get('segments', []):
        ws = [w for w in tr.get('words', []) if s['t0'] - 20 <= w['t0'] <= s['t1'] + 20]
        segs.append({'t0': s['t0'], 't1': s['t1'], 'text': s['text'], 'words': ws})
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
