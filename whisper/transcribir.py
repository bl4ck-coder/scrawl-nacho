"""Whisper para Scrawl de Nacho: transcribe un WAV con la misma calidad que el vigía y escribe el
transcript en JSON por stdout (formato `TranscriptData` de Scrawl).

Lo llama Scrawl al cortar la grabación (src/win/whisper.rs), con el python del venv del vigía
(%LOCALAPPDATA%/voz-scrawl/venv). Reusa `vigia_voz.transcribir` tal cual: large-v3-turbo int8,
language="es", el mismo PROMPT de vocabulario, GPU 1050 Ti si hay >= 1300 MB libres y si no CPU,
filtro de alucinaciones enteras y una frase por segmento. Los tiempos son ms desde el primer
sample del WAV, que es el mismo cero que usan marks/keyframes.

Uso: python transcribir.py <audio.wav> [--cpu]
Sale con 0 y el JSON en stdout; con otro código si falla (Scrawl usa entonces su motor propio).
"""
import json, os, sys

VIGIA = os.environ.get('SCRAWL_VIGIA_DIR') or \
    'C:/Users/nachi/ObsidianVaults/mirror-brain/01-Projects/Design-Agent/herramientas/voz'


def motor():
    """El vigía si está (PC de Nacho: una sola copia manda), si no `motor.py` de esta carpeta,
    que es la misma transcripción copiada para que el fork ande en cualquier PC."""
    if os.path.isfile(os.path.join(VIGIA, 'vigia_voz.py')):
        sys.path.insert(0, VIGIA)
        import vigia_voz
        return vigia_voz
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import motor as m
    return m


def main():
    a = sys.argv[1:]
    if not a:
        print(__doc__, file=sys.stderr)
        return 2
    tr, meta = motor().transcribir(a[0], forzar_cpu='--cpu' in a)
    # Lo que no es de TranscriptData va a stderr (Scrawl lo anota en su log).
    print(json.dumps({'device': meta['device'], 'proc_s': meta['proc_s'], 'audio_s': meta['audio_s'],
                      'quitados': meta['quitados']}, ensure_ascii=False), file=sys.stderr)
    sys.stdout.buffer.write(json.dumps(tr, ensure_ascii=False).encode('utf-8'))
    return 0


if __name__ == '__main__':
    sys.exit(main())
