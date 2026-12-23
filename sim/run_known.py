"""Gain when the receiver already knows part of the packet (callsign, header, coarse position).
Real GF16 (72,36) code, perfect sync, one burst. Known code symbols are pinned; their energy is still spent on air."""
import json, zlib, numpy as np
from multiprocessing import Pool
from astr_sim import *
def job(a):
    n, ch, t = a; rng = np.random.default_rng(zlib.crc32(repr(a).encode())); c = GF16(72, 36)
    pos = np.random.default_rng(4).permutation(72)[:n]
    def f(s):
        ok = 0
        for _ in range(3):
            tx = rng.integers(0, 16, (200, 72)); Y, A = channel(rng, tx, 16, s, 5., ch)
            lm = np.take_along_axis(sym_metric(Y, A, 1, True), np.arange(16) ^ tx[..., None], 2)
            lm[:, pos, 1:] = -60; lm[:, pos, 0] = 0
            ok += c.decode_zero(lm).sum()
        return 1 - ok / 600
    return a, round(threshold(f, 1 - t, lo=-28), 1)
if __name__ == "__main__":
    N = (0, 9, 16); C = ("awgn", "moderate", "poor")
    with Pool(8) as p: R = dict(p.map(job, [(n, c, t) for n in N for c in C for t in (.5, .9)], chunksize=1))
    for n in N: print(f"known bits {4*n:3}: " + " | ".join(f"{c} {R[n,c,.5]} {R[n,c,.9]}" for c in C))
    json.dump({repr(k): v for k, v in R.items()}, open("sim/results_known.json", "w"), indent=1)
