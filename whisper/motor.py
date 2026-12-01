"""Motor Whisper de Scrawl de Nacho, sin depender de nada fuera del repo.

Es una copia de las funciones de transcripción de `vigia_voz.py` (el vigía que transcribe las
capturas en la PC de Nacho), para que este fork funcione en cualquier PC. `transcribir.py` usa el
vigía si lo encuentra (así una sola copia manda en la PC de Nacho) y si no, este archivo.

Mismos valores con los que se midió el 1,1 % de errores (INFORME.md): faster-whisper
large-v3-turbo int8, idioma «es», el mismo PROMPT de vocabulario, VAD, beam 5, GPU si hay
>= 1300 MB libres y si no CPU, filtro de alucinaciones enteras y una frase por segmento.

Se puede cambiar sin tocar código (cambiarlos obliga a medir de nuevo):
  SCRAWL_WHISPER_LANG    idioma («es» por defecto; «auto» = que Whisper lo detecte)
  SCRAWL_WHISPER_PROMPT  vocabulario que se le pasa a Whisper como initial_prompt
  SCRAWL_WHISPER_MODEL   modelo de faster-whisper (large-v3-turbo por defecto)

Necesita: pip install faster-whisper numpy (y para GPU: nvidia-cublas-cu12 "nvidia-cudnn-cu12==9.*").
"""
import os, re, subprocess, sys, time, wave

MODELO = os.environ.get('SCRAWL_WHISPER_MODEL') or 'large-v3-turbo'
FUENTE = 'whisper:' + MODELO
IDIOMA = os.environ.get('SCRAWL_WHISPER_LANG') or 'es'
# El mismo texto con el que se midió (INFORME.md): cambiarlo obliga a medir de nuevo.
PROMPT = os.environ.get('SCRAWL_WHISPER_PROMPT') or (
    'Nacho revisa páginas web y habla de diseño: cursiva, footer, header, liquid glass, scroll, '
    'hover, zoom, pantallazo, transición, slop, logo, PNG, fondo, Forja, Portcuer, poltrona, '
    'lonja, Jev, Scrawl, ChatGPT.')
# Frases que Whisper inventa sobre silencio. Se saca un segmento SOLO si es entero una de estas
# (fullmatch, sin contar puntuación): una frase real que dice «subtítulo» o «gracias» con más
# contenido se queda.
_ALU = [
    r'subt[ií]tulos? (realizados?|hechos?|creados?|generados?|por)( por)?( \w+){0,8}',
    r'(\w+ ){0,6}amara\.org( \w+){0,4}',
    r'gracias por (ver|mirar|su atenci[oó]n)( (el|este|mi|nuestro) (video|v[ií]deo|canal))?',
    r'(no te olvides de |no olvides |por favor )?suscr[ií]bete( al canal| a mi canal| y dale like)?',
    r'transcripci[oó]n (realizada|hecha) por( \w+){0,6}',
]
ALUCINACIONES = re.compile(r'^(' + '|'.join(_ALU) + r')$', re.I)
VRAM_MIN_MB = 1300


def log(*a):
    print(' '.join(str(x) for x in a), file=sys.stderr, flush=True)


def es_alucinacion(texto):
    t = re.sub(r"[^\w.' ]+", ' ', texto.lower()).replace(' .', ' ')
    t = re.sub(r'\s+', ' ', t).strip(' .')
    return bool(t) and bool(ALUCINACIONES.match(t))


def dlls_cuda():
    import importlib
    for mod in ('nvidia.cublas', 'nvidia.cudnn'):
        try:
            m = importlib.import_module(mod)
        except ImportError:
            return False
        for base in m.__path__:
            p = os.path.join(base, 'bin')
            if os.path.isdir(p):
                os.add_dll_directory(p)
                os.environ['PATH'] = p + os.pathsep + os.environ['PATH']
    return True


def vram_libre_mb():
    try:
        out = subprocess.run(['nvidia-smi', '--query-gpu=memory.free', '--format=csv,noheader,nounits'],
                             capture_output=True, text=True, timeout=10,
                             creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0)).stdout
        return int(out.strip().splitlines()[0])
    except Exception:
        return 0


def audio_16k(path):
    import numpy as np
    w = wave.open(path, 'rb')
    n, sr, ch, sw = w.getnframes(), w.getframerate(), w.getnchannels(), w.getsampwidth()
    a = np.frombuffer(w.readframes(n), dtype={2: np.int16, 4: np.int32}[sw]).astype(np.float32)
    a /= 32768.0 if sw == 2 else 2147483648.0
    if ch > 1:
        a = a.reshape(-1, ch).mean(1)
    if sr != 16000:
        idx = np.arange(0, len(a), sr / 16000.0)
        a = np.interp(idx, np.arange(len(a)), a).astype(np.float32)
    return a


def transcribir(wav, forzar_cpu=False):
    from faster_whisper import WhisperModel
    a = audio_16k(wav)
    dur_ms = int(len(a) / 16)
    intentos = []
    if not forzar_cpu and dlls_cuda() and vram_libre_mb() >= VRAM_MIN_MB:
        intentos.append('cuda')
    intentos.append('cpu')
    for dev in intentos:
        try:
            t0 = time.time()
            m = WhisperModel(MODELO, device=dev, compute_type='int8', cpu_threads=6)
            segs, _ = m.transcribe(a, language=None if IDIOMA == 'auto' else IDIOMA, initial_prompt=PROMPT,
                                   word_timestamps=True, vad_filter=True, beam_size=5,
                                   condition_on_previous_text=False)
            segs = list(segs)
            dt = time.time() - t0
            break
        except Exception as e:  # GPU ocupada o sin librerías: CPU
            log('  falló en', dev, repr(e)[:200])
            if dev == 'cpu':
                raise
    palabras, segmentos, quitados = [], [], []
    for s in segs:
        texto = s.text.strip()
        if not texto:
            continue
        if es_alucinacion(texto):
            quitados.append(texto)
            continue
        ws = [{'t0': min(int(w.start * 1000), dur_ms), 't1': min(int(w.end * 1000), dur_ms),
               'text': w.word.strip()} for w in (s.words or []) if w.word.strip()]
        palabras += ws
        segmentos.append({'t0': min(int(s.start * 1000), dur_ms), 't1': min(int(s.end * 1000), dur_ms),
                          'text': texto})
    if palabras:  # una frase por segmento, para que cada frase tenga su segundo
        segmentos = frases(palabras)
    tr = {'source': FUENTE, 'model': MODELO, 'text': ' '.join(s['text'] for s in segmentos),
          'segments': segmentos}
    if palabras:
        tr['words'] = palabras
    meta = {'device': dev, 'proc_s': round(dt, 1), 'audio_s': round(dur_ms / 1000, 1), 'quitados': quitados}
    return tr, meta


def frases(palabras, pausa_ms=800, largo=25):
    """Corta las palabras en frases: punto, pausa de 0,8 s, coma con 8+ palabras, o 25 palabras."""
    out, cur = [], []
    for w in palabras:
        if cur:
            prev = cur[-1]
            corta = (prev['text'].endswith(('.', '?', '!')) or w['t0'] - prev['t1'] >= pausa_ms
                     or (prev['text'].endswith(',') and len(cur) >= 8) or len(cur) >= largo)
            if corta:
                out.append(cur)
                cur = []
        cur.append(w)
    if cur:
        out.append(cur)
    return [{'t0': c[0]['t0'], 't1': c[-1]['t1'], 'text': ' '.join(w['text'] for w in c)} for c in out]
