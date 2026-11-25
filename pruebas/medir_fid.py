"""Corre medida/medir.py SIN cambios, apuntando su carpeta S a scratch/scn/fid (oro + out)."""
import sys
sys.path.insert(0, 'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz/medida')
import medir
medir.S = 'C:/Users/nachi/AppData/Local/hermes/cache/scratch/scn/fid'
cands = sys.argv[1:]
res = sorted((medir.medir(c) for c in cands), key=lambda r: r['wer'])
print(f"{'candidato':24} {'WER%':>5} {'EN/min':>6} {'diseño':>8} {'deict med':>9} {'≤1,5s':>6} {'s/min':>6}")
for r in res:
    print(f"{r['cand']:24} {r['wer']:5} {r['en_min']:6} {r['diseno']:>8} {str(r['deictico_med_ms']):>9} {r['deictico_1500']:>6} {str(r['s_por_min']):>6}")
