"""Crowded band: single bursts at random times and frequencies (astr_pick_offset_hz range), 0 to 20 dB above a floor level.
usage: crowd.py receiver channel floor_snr average_on_air seed workdir threads"""
import sys, os, json, subprocess, wave; sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sim"))
import numpy as np
from hf_channel import hf_channel, CONDITIONS
rx, ch, snr, load, seed, wd, th = sys.argv[1], sys.argv[2], float(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]), sys.argv[6], sys.argv[7]
FS = 8000; rng = np.random.default_rng(seed); SEC = 160; L = SEC * FS; x = np.zeros(L); sent = {}; root = os.path.join(os.path.dirname(__file__), "..")
for i in range(round(load * (SEC - 20) / 20)):
    p = rng.bytes(16).hex(); tones = [int(c, 16) for c in subprocess.run([root + "/c/astr-tx", "-x", p], capture_output=True, text=True, check=True).stdout.split()[1]]
    f0 = rng.choice([rng.uniform(305, 1320), rng.uniform(1630, 2620)]); up = rng.uniform(0, 20)
    s = 10**(up / 20) * np.exp(2j * np.pi * (np.cumsum(5. * np.repeat(tones, FS // 5)) / FS + f0 * np.arange(20 * FS) / FS))
    y = hf_channel(s, 300, *CONDITIONS[ch], seed=int(rng.integers(1 << 31)), psig=.5 * 10**(up / 10)); st = int(rng.uniform(0, L - len(y))); x[st:st + len(y)] += y; sent[p] = up
x += rng.standard_normal(L) * np.sqrt(.5 / 10**(snr / 10) * (FS / 2) / 2500); fn = f"{wd}/crowd_{ch}_{load}_{seed}.wav"
with wave.open(fn, "wb") as w: w.setnchannels(1); w.setsampwidth(2); w.setframerate(FS); w.writeframes((x / np.abs(x).max() * 30000).astype("<i2").tobytes())
o = [json.loads(l)["payload"] for l in subprocess.run([rx, "--json", "--threads", th, fn], capture_output=True, text=True, check=True).stdout.splitlines()]; os.remove(fn)
g = lambda a, b: (lambda v: f"{100*np.mean(v):.0f}% of {len(v)}")([p in o for p, u in sent.items() if a <= u < b])
print(f"crowd {ch} floor {snr} dB, {load} on air: weakest quarter {g(0,5)}, next {g(5,10)}, strong half {g(10,21)}, false {len([p for p in o if p not in sent])}")
