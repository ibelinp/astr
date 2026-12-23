"""End-to-end test: C transmitter tones -> independent HF channel (sim/hf_channel.py) -> 8 kHz audio file -> Rust receiver.
usage: end_to_end.py receiver channel snr repeats seed [workdir] [extra receiver options]     prints one result line"""
import sys, os, json, subprocess, tempfile, wave; sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sim"))
import numpy as np
from hf_channel import hf_channel, CONDITIONS
rx, ch, snr, R, seed = sys.argv[1], sys.argv[2], float(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]); wd = sys.argv[6] if len(sys.argv) > 6 else tempfile.gettempdir()
FS = 8000; rng = np.random.default_rng(seed); T = 20 * R; slots = {1: 12, 2: 6, 4: 3}[R]; L = int((slots * (T + 3) + 3) * FS)
x = np.zeros(L); sent = {}; root = os.path.join(os.path.dirname(__file__), "..")
for i in range(slots):
    for f in np.arange(330, 2560, 160):
        p = rng.bytes(16).hex(); tones = np.tile([int(c, 16) for c in subprocess.run([root + "/c/astr-tx", "-x", p], capture_output=True, text=True, check=True).stdout.split()[1]], R)
        f0 = f + rng.uniform(-20, 20); dr = rng.uniform(-.03, .03); t = np.arange(T * FS) / FS
        s = np.exp(2j * np.pi * (np.cumsum(5. * np.repeat(tones, FS // 5)) / FS + f0 * t + dr * t * t / 2))
        y = hf_channel(s, 300, *CONDITIONS[ch], seed=int(rng.integers(1 << 31)), psig=.5); st = int((i * (T + 3) + 1 + rng.uniform(-1, 1)) * FS + FS / 2)
        x[st:st + len(y)] += y; sent[p] = (st / FS, f0)
x += rng.standard_normal(L) * np.sqrt(.5 / 10**(snr / 10) * (FS / 2) / 2500)
nc = int(os.environ.get("CARRIERS", 0))                      # steady carriers, each 20 dB stronger than a signal
for f in rng.uniform(300, 2600, nc): x += 10 * np.cos(2 * np.pi * (f * np.arange(L) / FS + rng.random()))
fn = os.path.join(wd, f"e2e_{ch}_{snr}_{R}_{seed}_{nc}_{os.getpid()}.wav")
with wave.open(fn, "wb") as w: w.setnchannels(1); w.setsampwidth(2); w.setframerate(FS); w.writeframes((x / np.abs(x).max() * 20000).astype("<i2").tobytes())
o = [json.loads(l) for l in subprocess.run([rx, "--json", *sys.argv[7:], fn], capture_output=True, text=True, check=True).stdout.splitlines()]; os.remove(fn)
ok = [d for d in o if d["payload"] in sent]; got = {d["payload"] for d in ok}; dt = [((d["time_s"] - sent[d["payload"]][0] + 10) % 20) - 10 for d in ok]
print(f"{str(nc) + ' carriers ' if nc else ''}{ch:9}{snr:6.1f} dB x{R}: {len(got):3}/{len(sent)} = {100*len(got)/len(sent):3.0f}%  false {len(o)-len(ok)}  used {np.bincount([d['repeats'] for d in ok], minlength=5)[1:].tolist()}  SNR shown {np.mean([d['snr_db'] for d in ok]) if ok else 0:.1f}  time error {1e3*np.std(dt) if ok else 0:.0f} ms  freq error {np.std([d['freq_hz']-sent[d['payload']][1] for d in ok]) if ok else 0:.2f} Hz")
