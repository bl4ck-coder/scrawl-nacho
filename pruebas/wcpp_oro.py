"""whisper.cpp (release oficial b5907, whisper-cli) sobre el oro, con large-v3-turbo q8_0, es, el PROMPT del
vigía, VAD silero y tiempos por token con DTW. Palabras = tokens unidos (un token con espacio adelante
empieza palabra). Escribe fid/out/<nombre>.json en el formato de medir.py.
Uso: python wcpp_oro.py <nombre> <cuda|cpu> [--sin-vad] [--sin-dtw]"""
import json, os, glob, subprocess, sys, time, wave, re
sys.path.insert(0, 'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz')
import vigia_voz
W = 'C:/Users/nachi/AppData/Local/hermes/cache/scratch/scn/wcpp'
OUT = 'C:/Users/nachi/AppData/Local/hermes/cache/scratch/scn/fid/out'
FRIO = 'D:/mirror-brain-frio/voces-scrawl'
ORO = sorted(os.path.basename(f)[:-4] for f in glob.glob(
    'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz/medida/oro/*.txt'))
nombre, dev = sys.argv[1], sys.argv[2]
vad, dtw = '--sin-vad' not in sys.argv, '--sin-dtw' not in sys.argv
exe = f'{W}/{"cuda" if dev == "cuda" else "cpu"}/Release/whisper-cli.exe'

def correr(wav, base):
    args = [exe, '-m', f'{W}/ggml-large-v3-turbo-q8_0.bin', '-f', wav, '-l', 'es', '--prompt', vigia_voz.PROMPT,
            '-ojf', '-of', base, '-bs', '5', '-t', '6', '-np']
    if vad: args += ['--vad', '-vm', f'{W}/ggml-silero-v5.1.2.bin']
    if dtw: args += ['-dtw', 'large.v3.turbo']
    if dev != 'cuda': args += ['-ng']
    t0 = time.time(); r = subprocess.run(args, capture_output=True, text=True, encoding='utf-8', errors='replace')
    if r.returncode: raise RuntimeError(r.stderr[-800:])
    return json.load(open(base + '.json', encoding='utf-8')), round(time.time() - t0, 1)

def palabras(d, dur_ms):
    ws = []
    for s in d['transcription']:
        if vigia_voz.es_alucinacion(s['text'].strip()): continue
        for t in s['tokens']:
            tx = t['text']
            if tx.startswith('[_') or not tx.strip() and not tx: continue
            if tx.startswith('[_'): continue
            t0 = t['t_dtw'] * 10 if dtw and t.get('t_dtw', -1) >= 0 else t['offsets']['from']
            t1 = t['offsets']['to']
            if tx.startswith(' ') or not ws:
                if tx.strip(): ws.append({'t0': min(t0, dur_ms), 't1': min(max(t1, t0), dur_ms), 'text': tx.strip()})
            else:
                ws[-1]['text'] += tx; ws[-1]['t1'] = min(max(t1, ws[-1]['t1']), dur_ms)
    return [w for w in ws if w['text']]

if __name__ == '__main__':
    res = {'nombre': nombre, 'modelo': f'whisper.cpp b5907 large-v3-turbo q8_0 vad={vad} dtw={dtw}', 'device': dev, 'bundles': {}}
    for b in ORO:
        wav = f'{FRIO}/{b}.scrawl/audio.wav'
        w = wave.open(wav); dur = w.getnframes() / w.getframerate(); w.close()
        d, dt = correr(wav, f'{W}/{nombre}-{b}')
        ws = palabras(d, int(dur * 1000))
        segs = vigia_voz.frases(ws) if ws else []
        i = 0
        for s in segs:  # frases() parte las palabras en orden: se reparten sin repetir
            n = len(s['text'].split()); s['words'] = ws[i:i + n]; i += n
        res['bundles'][b] = {'audio_s': round(dur, 1), 'proc_s': dt, 'segments': segs}
        print(nombre, b, len(ws), 'palabras', dt, 's |', ' '.join(x['text'] for x in ws)[:90], flush=True)
        json.dump(res, open(f'{OUT}/{nombre}.json', 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
