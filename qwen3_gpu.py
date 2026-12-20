import os, sys, wave, array

# Qwen3-ASR 0.6B OpenVINO iGPU daemon, same stdin/stdout line protocol
# as sensevoice.py: read a wav path per line, print recognised text.
# Model (int8 OpenVINO IR, ~928MB) is NOT baked into the image; it is
# mounted/downloaded separately. Search order:
#   $QWEN3_OV_MODEL, /data/qwen3-ov, /app/qwen3-ov
# Any init failure exits nonzero so the Rust side falls back to
# SenseVoice and logs it. Device via $QWEN3_OV_DEVICE (default GPU).

_lang = os.environ.get("SENSEVOICE_LANG", "auto").strip().lower()
_lang_map = {"en": "English", "yue": "Cantonese", "zh": "Chinese",
             "ja": "Japanese", "ko": "Korean"}
_lang_name = _lang_map.get(_lang)  # None = auto-detect

_model = None
for _cand in (os.environ.get("QWEN3_OV_MODEL", ""), "/data/qwen3-ov",
              "/app/qwen3-ov"):
    if _cand and os.path.isdir(_cand):
        _model = _cand
        break
if not _model:
    print("qwen3_gpu: model dir not found", file=sys.stderr, flush=True)
    sys.exit(2)

try:
    import openvino_genai as genai
    _cache = os.environ.get("OV_CACHE_DIR", "/data/ov_cache")
    try:
        os.makedirs(_cache, exist_ok=True)
    except Exception:
        _cache = "/tmp/ov_cache"
        os.makedirs(_cache, exist_ok=True)
    pipe = genai.ASRPipeline(_model, os.environ.get("QWEN3_OV_DEVICE", "GPU"),
                             CACHE_DIR=_cache)
except Exception as e:
    print(f"qwen3_gpu: init failed: {e!r}", file=sys.stderr, flush=True)
    sys.exit(3)


def trim_silence(samples, sr):
    if not samples:
        return []
    frame = max(1, sr // 50)
    n_frames = (len(samples) + frame - 1) // frame
    rms = []
    for i in range(n_frames):
        seg = samples[i * frame:(i + 1) * frame]
        rms.append((sum(x * x for x in seg) / len(seg)) ** 0.5)
    peak = max(rms)
    if peak < 0.004:
        return []
    thresh = max(0.004, peak * 0.05)
    first = next(i for i, r in enumerate(rms) if r >= thresh)
    last = n_frames - 1 - next(i for i, r in enumerate(reversed(rms)) if r >= thresh)
    pad = 5
    return samples[max(0, (first - pad) * frame):min(len(samples), (last + 1 + pad) * frame)]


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
        cfg = pipe.get_generation_config()
        if _lang_name:
            try:
                cfg.language = _lang_name
            except Exception:
                pass
        res = pipe.generate(samples, cfg)
        text = res.texts[0] if getattr(res, "texts", None) else str(res)
        print(text.strip().replace("\n", " "), flush=True)
    except Exception as e:
        print(f"qwen3_gpu: infer failed: {e!r}", file=sys.stderr, flush=True)
        print("", flush=True)
