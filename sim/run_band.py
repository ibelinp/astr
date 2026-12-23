"""Interference tests with real packets. usage: run_band.py out.json procs trials test [...]"""
import sys, json, zlib, numpy as np
from multiprocessing import Pool
from astr_sim import *; from nbcode import Codec; from stress import clean_wave, N, BAUD, FS, TOT, SP, DP, SC; from rx import receive
C = None; PTS = [("awgn", -21.), ("moderate", -16.)]
TESTS = {"nothing": {}, "2 carriers": dict(carriers=2), "2 carriers, no removal": dict(carriers=2, rx=dict(carriers=False)), "5 carriers": dict(carriers=5)}
for l in (5, 15, 30): TESTS[f"load {l}"] = dict(load=l); TESTS[f"load {l}, no subtraction"] = dict(load=l, rx=dict(cancel=False))
def trial(rng, snr, ch, load=0, carriers=0, rx={}):
    """One wanted burst in the middle of a slice long enough to hold every burst that overlaps it."""
    amp = lambda db: np.sqrt(10**((db + REF) / 10) / BAUD / N); pad = TOT if load else 20; L = (2 * pad + TOT + 6) * N
    x = (rng.standard_normal(L) + 1j * rng.standard_normal(L)) / np.sqrt(2)
    def put(db, st, f):
        b = rng.bytes(16); t = np.zeros(TOT, int); t[SP] = SC; t[DP] = C.encode(b); x[st:st + TOT * N] += amp(db) * clean_wave(rng, t, f, rng.uniform(-.03, .03), ch); return b
    want = put(snr, pad * N + int(rng.integers(0, 4 * N)), rng.uniform(-160, 160))
    others = [put(rng.uniform(-22, 0), int(rng.integers(0, L - TOT * N)), rng.uniform(-160, 160)) for _ in range(rng.poisson(load * 320 / 2800 * 2.06))]
    for _ in range(carriers): x += amp(rng.uniform(-15, 5)) * np.exp(2j * np.pi * (rng.uniform(-160, 160) * np.arange(L) / FS + rng.random()))
    got = receive(x * 10**rng.uniform(-2, 2), C, K=16 if load else 8, **rx)
    return want in got, sum(b in got for b in others), len(others), len(set(got) - set(others) - {want})
def job(a):
    global C
    n, ch, s, r = a; C = C or Codec(); return a, trial(np.random.default_rng([zlib.crc32(ch.encode()), r]), s, ch, **TESTS[n])
if __name__ == "__main__":
    out, procs, tr, names = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4:]; T = {}
    with Pool(procs) as p:
        for a, v in p.imap_unordered(job, [(n, *q, r) for n in names for q in PTS for r in range(tr)]): T.setdefault(a[0], {}).setdefault(f"{a[1]} {a[2]}", np.zeros(4))[:] += v
    for n in names: print(f"{n:26}" + "  ".join(f"{k}: wanted {100*v[0]/tr:3.0f}%, others {100*v[1]/max(v[2],1):3.0f}% of {v[2]:.0f}, false {v[3]:.0f}" for k, v in T[n].items()), flush=True)
    json.dump({n: {k: v.tolist() for k, v in d.items()} for n, d in T.items()}, open(out, "w"), indent=1)
