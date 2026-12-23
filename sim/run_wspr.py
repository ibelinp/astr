"""WSPR's waveform (bound, perfect sync) and short-payload ASTR (real GF16 code, perfect sync) in the same channels.
WSPR: 162 symbols at 1.4648 baud; each carries 1 data bit (2 candidate tones once the known sync bit is removed), 50 bits.
usage: run_wspr.py wspr|short procs"""
import sys, json, zlib, numpy as np
from multiprocessing import Pool
from astr_sim import *
def rep(rng, c, snr, ch, R, F=400):
    ok = 0
    for _ in range(F // 200):
        tx = rng.integers(0, 16, (200, 72)); tot = 0
        for _ in range(R):
            Y, A = channel(rng, tx, 16, snr, 5., ch); tot = tot + sym_metric(Y, A, 1, True)
        ok += c.decode_zero(np.take_along_axis(tot, np.arange(16) ^ tx[..., None], 2)).sum()
    return 1 - ok / F
def job(a):
    kind, x, ch, t = a; rng = np.random.default_rng(zlib.crc32(repr(a).encode()))
    if kind == "wspr": f = lambda s: dt_fer(rng, 50, 2, 162, s, 1.4648, ch, x, 1000)
    else:
        k, R = x; c = GF16(72, k // 4); f = lambda s: rep(rng, c, s, ch, R)
    return a, round(threshold(f, 1 - t, lo=-36 if a[0] == "wspr" else -26 - 2 * x[1] ** .5), 1)
if __name__ == "__main__":
    X = {"wspr": [1, 3], "short": [(80, 1), (80, 2), (80, 4)]}[sys.argv[1]]
    J = [(sys.argv[1], x, c, t) for x in X for c in CH for t in (.5, .9)]
    with Pool(int(sys.argv[2])) as p: R = dict(p.map(job, J, chunksize=1))
    for x in X: print(f"{sys.argv[1]} {str(x):10}" + "".join(f"{c[:4]} {R[sys.argv[1], x, c, .5]:6} {R[sys.argv[1], x, c, .9]:6} | " for c in CH))
    json.dump({repr(k): v for k, v in R.items()}, open(f"sim/results_{sys.argv[1]}.json", "w"), indent=1)
