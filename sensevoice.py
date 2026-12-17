import sys, sherpa_onnx
rec = sherpa_onnx.OfflineRecognizer.from_sense_voice(
    model="/app/sensevoice/model.int8.onnx", tokens="/app/sensevoice/tokens.txt",
    num_threads=2, use_itn=True, language="auto")
import wave
for line in sys.stdin:
    path=line.strip()
    if not path: continue
    try:
        w=wave.open(path); sr=w.getframerate()
        import array; a=array.array('h'); a.frombytes(w.readframes(w.getnframes()))
        samples=[x/32768 for x in a]
        s=rec.create_stream(); s.accept_waveform(sr,samples); rec.decode_stream(s)
        print(s.result.text.strip(),flush=True)
    except Exception as e:
        print("",flush=True)
