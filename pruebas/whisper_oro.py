"""El oro por whisper/transcribir.py (lo mismo que llama Scrawl de Nacho al cortar), como subproceso.
Escribe fid/out/<nombre>.json en el formato de medir.py, con el tiempo de pared de cada audio.
Uso: python whisper_oro.py <nombre> [--cpu]"""
import json, os, glob, subprocess, sys, time, wave
OUT = 'C:/Users/nachi/AppData/Local/hermes/cache/scratch/scn/fid/out'
PY = os.path.expandvars(r'%LOCALAPPDATA%\voz-scrawl\venv\Scripts\python.exe')
SCRIPT = 'C:/Users/nachi/Projects/scrawl-nacho/whisper/transcribir.py'
FRIO = 'D:/mirror-brain-frio/voces-scrawl'
ORO = sorted(os.path.basename(f)[:-4] for f in glob.glob(
    'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz/medida/oro/*.txt'))
nombre = sys.argv[1]
res = {'nombre': nombre, 'modelo': 'whisper/transcribir.py (faster-whisper turbo, vigía)', 'device': None, 'bundles': {}}
for b in ORO:
    wav = f'{FRIO}/{b}.scrawl/audio.wav'
    w = wave.open(wav); dur = w.getnframes() / w.getframerate(); w.close()
    t0 = time.time()
    r = subprocess.run([PY, SCRIPT, wav] + (['--cpu'] if '--cpu' in sys.argv else []), capture_output=True,
                       env=dict(os.environ, PYTHONUTF8='1'))
    dt = round(time.time() - t0, 1)
    assert r.returncode == 0, r.stderr.decode('utf-8', 'replace')[-600:]
    tr = json.loads(r.stdout.decode('utf-8'))
    meta = json.loads(r.stderr.decode('utf-8', 'replace').strip().splitlines()[-1])
    res['device'] = meta['device']
    ws = tr.get('words', [])
    segs = []
    i = 0
    for s in tr['segments']:
        n = len(s['text'].split())
        segs.append(dict(s, words=ws[i:i + n])); i += n
    res['bundles'][b] = {'audio_s': round(dur, 1), 'proc_s': dt, 'segments': segs}
    print(nombre, b, meta['device'], len(ws), 'palabras', dt, 's pared,', meta['proc_s'], 's modelo', flush=True)
json.dump(res, open(f'{OUT}/{nombre}.json', 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
