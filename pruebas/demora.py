"""Demora entre que suena una palabra y que aparece en el overlay.

Lee las líneas «Handy: vivo t=<ms desde arranque> oído=<ms>» del log de Scrawl (SCRAWL_HANDY_TRAZA=1)
y el voz.json de voz-local del mismo WAV (cuándo suena cada palabra, calibrado). El reloj del log
arranca cuando arranca la grabación, igual que el audio (SCRAWL_AUDIO_FILE empieza ahí), así que
demora = t_aparece - fin_de_la_palabra_en_el_audio.
Uso: python demora.py <scrawl.log> <desde_ms_epoch> <voz.json>
"""
import json, re, statistics, sys

log, desde, vj = sys.argv[1], int(sys.argv[2]), sys.argv[3]
apar = []
for l in open(log, encoding='utf-8', errors='replace'):
    m = re.match(r'\[(\d+)\] Handy: vivo t=(\d+) ms oído=(\d+) ms: (.*)', l.rstrip('\n'))
    if m and int(m.group(1)) >= desde:
        apar.append((int(m.group(2)), m.group(4).split()))
pal = json.load(open(vj, encoding='utf-8'))['palabras']
norm = lambda w: re.sub(r'\W', '', w.lower())
res = []
for i, p in enumerate(pal):
    for t, ws in apar:
        if len(ws) > i and norm(ws[i]) == norm(p['palabra']):
            res.append((p['palabra'], round(p['fin'] * 1000), t, t - round(p['fin'] * 1000)))
            break
for r in res:
    print(f'{r[0]:>16}  suena hasta {r[1]:>6} ms  aparece {r[2]:>6} ms  demora {r[3]:>5} ms')
d = [r[3] for r in res]
if d:
    print(f'{len(d)}/{len(pal)} palabras · demora mediana {statistics.median(d)} ms · mín {min(d)} · máx {max(d)}')
