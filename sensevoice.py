import os, sys, wave, array
import sherpa_onnx

# Channel language locked by the Rust side via env (spawn per channel).
# sherpa-onnx SenseVoice valid values: auto, zh, en, ja, ko, yue.
_lang = os.environ.get("SENSEVOICE_LANG", "auto").strip().lower()
if _lang not in ("auto", "zh", "en", "ja", "ko", "yue"):
    _lang = "auto"

rec = sherpa_onnx.OfflineRecognizer.from_sense_voice(
    model="/app/sensevoice/model.int8.onnx", tokens="/app/sensevoice/tokens.txt",
    num_threads=2, use_itn=True, language=_lang)


def trim_silence(samples, sr):
    """RMS-energy trim of leading/trailing silence (pure Python, no deps).

    Returns [] for all-silence so the caller prints an empty line instead
    of feeding music/silence to the model (a common hallucination source).
    Keeps 100ms padding around speech. Threshold is adaptive: frames
    below max(absolute floor, 5% of peak frame RMS) count as silence.
    """
    if not samples:
        return []
    frame = max(1, sr // 50)  # 20ms frames
    n_frames = (len(samples) + frame - 1) // frame
    rms = []
    for i in range(n_frames):
        seg = samples[i * frame:(i + 1) * frame]
        rms.append((sum(x * x for x in seg) / len(seg)) ** 0.5)
    peak = max(rms)
    if peak < 0.004:  # whole segment is silence / near-silence
        return []
    thresh = max(0.004, peak * 0.05)
    first = next(i for i, r in enumerate(rms) if r >= thresh)
    last = n_frames - 1 - next(i for i, r in enumerate(reversed(rms)) if r >= thresh)
    pad = 5  # 100ms
    start = max(0, (first - pad) * frame)
    end = min(len(samples), (last + 1 + pad) * frame)
    return samples[start:end]


for line in sys.stdin:
    path = line.strip()
    if not path:
        continue
    try:
        w = wave.open(path)
        sr = w.getframerate()
        a = array.array('h')
        a.frombytes(w.readframes(w.getnframes()))
        samples = trim_silence([x / 32768 for x in a], sr)
        if not samples:
            print("", flush=True)
            continue
        s = rec.create_stream()
        s.accept_waveform(sr, samples)
        rec.decode_stream(s)
        print(s.result.text.strip(), flush=True)
    except Exception:
        print("", flush=True)
