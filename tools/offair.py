"""Hides ASTR bursts in real off-air recordings and counts how many the receiver finds. Ideal noise of the same strength is the yardstick.
usage: offair.py RECEIVER CHANNEL SNR IQ.wav [--avoid LOW HIGH] [--plain] [--threads N] [--seed N]
IQ.wav is a 16-bit I/Q recording from an SDR. It is cut into 3 kHz sideband channels. --avoid leaves out channels touching LOW..HIGH (Hz from the center).
SNR is against the quiet background of each channel, in 2500 Hz, not counting static crashes. --plain replaces the recording by ideal noise."""
import argparse, json, os, struct, subprocess, sys, tempfile, wave
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "sim"))
import numpy as np
from hf_channel import hf_channel, CONDITIONS
a = argparse.ArgumentParser(); [a.add_argument(k) for k in ("rx", "channel")]; a.add_argument("snr", type=float); a.add_argument("iq")
a.add_argument("--avoid", type=float, nargs=2, action="append", default=[]); a.add_argument("--plain", action="store_true"); a.add_argument("--threads", type=int, default=3); a.add_argument("--seed", type=int, default=1); a.add_argument("--keep")
o = a.parse_args(); root = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."); FS = 8000

def read_iq(path):
    b = open(path, "rb").read(4096); f = b.index(b"fmt ") + 8; kind, ch, rate, _, _, bits = struct.unpack("<HHIIHH", b[f:f + 16]); assert (ch, bits) == (2, 16), "16-bit I/Q only"
    x = np.fromfile(path, "<i2", offset=b.index(b"data") + 8); x = x[:len(x) // 2 * 2].reshape(-1, 2).astype(np.float32); return rate, x[:, 0] + 1j * x[:, 1]

rate, iq = read_iq(o.iq); sec = len(iq) // rate; X = np.fft.fft(iq[:sec * rate])       # one bin is 1/sec Hz
dials = [d for d in np.arange(-rate * .4, rate * .4 - 3000, 3000) if not any(d < hi and d + 3300 > lo for lo, hi in o.avoid)]

def audio(dial):                                                                        # upper sideband, 100 to 3000 Hz
    A = np.zeros(sec * FS, complex); k = np.arange(100 * sec, 3000 * sec); A[k] = X[(k + int(dial) * sec) % len(X)]; return np.real(np.fft.ifft(A)) * FS / rate * 2

def density(x):                                                                         # quiet background power per Hz: medians over time and frequency
    n = 1600; w = np.hanning(n); s = np.abs(np.fft.rfft(x[:len(x) // n * n].reshape(-1, n) * w)) ** 2; return np.median(s[:, 80:560]) / np.log(2) / (w ** 2).sum() * 2 / FS

def one(j):
    rng = np.random.default_rng([o.seed, j]); x = audio(dials[j]); n0 = density(x); crash = np.mean(x ** 2) / (n0 * 2900)
    if o.plain: x = rng.standard_normal(len(x)) * np.sqrt(n0 * FS / 2)
    p = n0 * 2500 * 10 ** (o.snr / 10); sent = set()
    for i in range(int((sec - 1) // 21.5)):
        for f in np.arange(330, 2600, 170):
            h = rng.bytes(16).hex(); sent.add(h); t = [int(c, 16) for c in subprocess.run([root + "/c/astr-tx", "-x", h], capture_output=True, text=True, check=True).stdout.split()[1]]
            s = np.exp(2j * np.pi * (np.cumsum(5. * np.repeat(t, FS // 5)) / FS + (f + rng.uniform(-25, 25)) * np.arange(20 * FS) / FS))
            y = hf_channel(s, 300, *CONDITIONS[o.channel], seed=int(rng.integers(1 << 31)), psig=.5); at = int((i * 21.5 + rng.uniform(0, 1.4)) * FS); x[at:at + len(y)] += y * np.sqrt(2 * p)
    with tempfile.TemporaryDirectory(dir=o.keep) as d:
        fn = d + "/a.wav"
        with wave.open(fn, "wb") as w: w.setnchannels(1); w.setsampwidth(2); w.setframerate(FS); w.writeframes((x / np.abs(x).max() * 30000).astype("<i2").tobytes())
        got = {json.loads(l)["payload"] for l in subprocess.run([o.rx, "--json", "--threads", "1", fn], capture_output=True, text=True, check=True).stdout.splitlines()}
    return len(got & sent), len(sent), len(got - sent), crash

with ThreadPoolExecutor(o.threads) as e: r = np.array(list(e.map(one, range(len(dials)))))
g, n, bad = r[:, :3].sum(0).astype(int)
print(f"{os.path.basename(o.iq)[:27]:28}{'ideal noise' if o.plain else 'off the air':12}{o.channel:9}{o.snr:6.1f} dB {g:5}/{n} = {100*g/n:3.0f}%  false {bad}  total power over background {10*np.log10(np.median(r[:,3])):.1f} dB  worst channels {' '.join(f'{int(100*r[i,0]/r[i,1])}% at {dials[i]/1000:+.1f} kHz' for i in np.argsort(r[:,0])[:4])}")
