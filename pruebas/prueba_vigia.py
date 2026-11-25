"""Prueba del vigía parcheado sobre COPIAS de dos capturas que el filtro viejo dejó en «¡Gracias!».
Cada copia arranca del scrawl.json.orig (texto de Handy), se procesa con el vigía en una casa y
carpeta de voces aparte (no toca D: ni el portapapeles... el portapapeles solo cambia si tiene el
resumen viejo, que no es el caso) y se compara contra Handy.
Uso: <venv python> prueba_vigia.py"""
import json, os, shutil, sys
S = 'C:/Users/nachi/AppData/Local/hermes/cache/scratch/scn/prueba-vigia'
os.environ['VOZ_CASA'] = S + '/casa'
os.environ['VOZ_VOCES'] = S + '/voces'
sys.path.insert(0, 'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz')
import vigia_voz
C = os.path.join(os.environ['LOCALAPPDATA'], 'Scrawl', 'captures')
for n in ('scrawl-1795222332509-3040', 'scrawl-1795223031577-1b30'):
    src, dst = f'{C}/{n}.scrawl', f'{S}/{n}.scrawl'
    shutil.rmtree(dst, ignore_errors=True)
    os.makedirs(dst)
    shutil.copy(src + '/scrawl.json.orig', dst + '/scrawl.json')
    shutil.copy(src + '/summary.md.orig', dst + '/summary.md')
    shutil.copy(src + '/audio.wav', dst + '/audio.wav')
    handy = json.load(open(dst + '/scrawl.json', encoding='utf-8'))['transcript']
    r = vigia_voz.procesar(dst, cpu='--cpu' in sys.argv, archivar=False)
    t = json.load(open(dst + '/scrawl.json', encoding='utf-8'))['transcript']
    print(n, 'resultado:', r)
    print('  handy  ', len(handy['text'].split()), 'palabras |', handy['text'][:160])
    print('  final  ', t['source'], len(t['text'].split()), 'palabras |', t['text'][:160])
    print('  summary:', open(dst + '/summary.md', encoding='utf-8').read().count('\n- #'), 'líneas #N')
