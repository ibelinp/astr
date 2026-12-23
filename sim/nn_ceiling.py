"""Upper limit on what ANY smarter demapper (neural or not) could gain in Gaussian noise + fading:
compare simple single-symbol noncoherent detection to a genie that knows the channel exactly."""
import numpy as np
from multiprocessing import Pool
from astr_sim import *

def genie_fer(rng, snr, baud, ch, F=1000, S=72, M=16, k=144, chips=16):
    tx = rng.integers(0, M, (F, S)); A = 10**((snr + REF - 10 * np.log10(baud)) / 20)
    if CH[ch] is None: H = np.ones((F, S, M), complex)
    else:
        sp, tau = CH[ch]
        a, b = (tap(rng, F, S * chips, 1 / baud / chips, sp).reshape(F, S, chips).mean(2) for _ in range(2))
        H = (a[..., None] + b[..., None] * np.exp(-2j * np.pi * np.arange(M) * baud * tau)) / np.sqrt(2)
    Y = (rng.standard_normal((F, S, M)) + 1j * rng.standard_normal((F, S, M))) / np.sqrt(2) + A * H * (np.arange(M) == tx[..., None])
    m = 2 * A * (H.conj() * Y).real - A * A * np.abs(H)**2
    i = (np.take_along_axis(m, tx[..., None], 2)[..., 0] - lse(m, 2) + np.log(M)).sum(1) / np.log(2)
    return np.minimum(1, 2.0**np.minimum(0, -(i - (k - 1)))).mean()

def job(a):
    kind, baud, ch, t = a; rng = np.random.default_rng(5)
    f = {"genie": lambda s: genie_fer(rng, s, baud, ch), "L1": lambda s: dt_fer(rng, 144, 16, 72, s, baud, ch, 1, 1000),
         "L2": lambda s: dt_fer(rng, 144, 16, 72, s, baud, ch, 2, 1000)}[kind]
    return a, threshold(f, 1 - t)
if __name__ == "__main__":
    J = [(k, b, c, t) for b in (5., 2.5, 1.25) for c in CH for t in (.5, .9) for k in ("L1", "L2", "genie")]
    with Pool(8) as p: R = dict(p.map(job, J, chunksize=1))
    for b in (5., 2.5, 1.25):
        for c in CH:
            for t in (.5, .9):
                l1, l2, g = (R[k, b, c, t] for k in ("L1", "L2", "genie"))
                print(f"{b:5} baud {c:9} {t:.0%}: L1 {l1:6.1f}  L2 {l2:6.1f}  genie {g:6.1f}  ceiling over L1 {l1-g:4.1f} dB, over L2 {l2-g:4.1f} dB")
