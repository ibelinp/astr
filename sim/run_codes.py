"""Compare codes at fixed SNRs on IDENTICAL noise and fading. Reports packets lost (%), perfect sync, one burst.
'both' = receiver tries single-symbol then 2-symbol detection and accepts either."""
import sys, json, numpy as np
from multiprocessing import Pool
from astr_sim import *; from nbcode import *
PTS = [("awgn", -22.), ("awgn", -21.5), ("awgn", -21.), ("moderate", -20.), ("moderate", -18.), ("poor", -18.)]
def job(a):
    (m, dv, seed), (ch, snr), blk = a; c = NB(m, 288 // m, 144 // m, dv, seed)
    rng = np.random.default_rng([blk, int(-10 * snr), len(ch)]); tx = rng.integers(0, 16, (100, 72)); Y, A = channel(rng, tx, 16, snr, 5., ch)
    co, nc = pair_metrics(Y, A, tx)
    if m == 8: g1, g2 = c.decode_zero(nc), c.decode_zero(co)
    else:
        ix = np.arange(16) ^ tx[..., None]; g1 = c.decode_zero(np.take_along_axis(sym_metric(Y, A, 1, True), ix, 2)); g2 = c.decode_zero(marginal(co))
    return a, (~g1).sum(), (~g2).sum(), (~(g1 | g2)).sum()
def run(codes, blocks, procs):
    J = [(c, p, b) for c in codes for p in PTS for b in range(blocks)]; T = {}
    with Pool(procs) as P:
        for a, *r in P.imap_unordered(job, J): T.setdefault(a[0], {}).setdefault(a[1], np.zeros(3))[:] += r
    print(f"{'code':22}" + "".join(f"{c[:4]+' '+str(s):>16}" for c, s in PTS) + "    lost %: 1-sym/2-sym/both")
    for c in codes: print(f"GF{1<<c[0]:<4}dv{c[1]:<5}seed{c[2]:<3}" + "".join(f"{'/'.join(f'{x/blocks:.0f}' for x in T[c][p]):>16}" for p in PTS), flush=True)
    return T
if __name__ == "__main__":
    S = {"gf16": [(4, d, s) for d in (2., 2.15, 2.3, 2.5) for s in (1, 2)], "gf256": [(8, d, s) for d in (2., 2.15) for s in (1, 2)]}[sys.argv[1]]
    run(S, int(sys.argv[2]), int(sys.argv[3]))
