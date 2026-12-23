"""Stress tests. receive() sees raw samples only: it estimates noise level, signal level, time, frequency and drift itself.
usage: stress.py out.json procs trials test [test ...]     (tests: keys of TESTS)"""
import sys, json, zlib, numpy as np
from multiprocessing import Pool
from astr_sim import *; from nbcode import *; import blind_sync as B
N = 64; BAUD = 5.; FS = N * BAUD; PER, NB_ = 8, 3; SLACK = 40; CODE = None
TOT, SP, DP, SC = B.frame(PER, NB_, 76)

def clean_wave(rng, tones, f0, dr, ch="awgn", glitch=0., curve=0., jump=0.):
    """glitch: rms phase jump at each tone change (rad). curve: peak of a half-sine frequency bow (Hz). jump: one sudden step (Hz)."""
    n = len(tones) * N; t = np.arange(n) / FS; T = n / FS
    ph = 2 * np.pi * np.cumsum(np.repeat(tones, N)) / N + 2 * np.pi * (f0 * t + dr * t * t / 2)
    if glitch: ph += np.repeat(np.cumsum(rng.normal(0, glitch, len(tones)) * np.r_[0, np.diff(tones) != 0]), N)
    if curve: ph += 2 * np.pi * np.cumsum(curve * np.sin(np.pi * t / T)) / FS
    if jump: ph += 2 * np.pi * jump * np.maximum(0, t - rng.uniform(0, T))
    s = np.exp(1j * ph)
    if CH[ch]:
        sp, tau = CH[ch]; g = [np.repeat(tap(rng, 1, n // 8, 8 / FS, sp)[0], 8) for _ in range(2)]
        s = (g[0] * s + g[1] * np.fft.ifft(np.fft.fft(s) * np.exp(-2j * np.pi * np.fft.fftfreq(n) * tau * FS))) / np.sqrt(2)
    return s

def make(rng, snr, ch="awgn", R=1, crash=0., crash_db=25., load=0, carriers=0, noise_only=False, **kw):
    amp = lambda db: np.sqrt(10**((db + REF) / 10) / BAUD / N)
    data = rng.integers(0, 16, 76); one = np.zeros(TOT, int); one[SP] = SC; one[DP] = data; tones = np.tile(one, R)
    L = (len(tones) + SLACK + 2) * N; cn = lambda n: (rng.standard_normal(n) + 1j * rng.standard_normal(n)) / np.sqrt(2)
    x = cn(L); t0 = int(rng.uniform(0, SLACK) * N); f0 = rng.uniform(-20, 4) * BAUD
    if not noise_only: x[t0:t0 + len(tones) * N] += amp(snr) * clean_wave(rng, tones, f0, rng.uniform(-.03, .03), ch, **kw)
    if crash:                                   # static: `crash` bursts per second, mean 40 ms, crash_db over the noise
        for _ in range(rng.poisson(crash * L / FS)):
            a = rng.integers(0, L); m = min(L - a, 1 + int(rng.exponential(.04) * FS)); x[a:a + m] += cn(m) * 10**((crash_db + rng.normal(0, 5)) / 20)
    for _ in range(rng.poisson(load * 240 / 2800 * (L + TOT * N) / (TOT * N)) if load else 0):   # `load` = bursts on air at once per 2.8 kHz
        o = np.zeros(TOT, int); o[SP] = SC; o[DP] = rng.integers(0, 16, 76)
        w = amp(rng.uniform(-22, 0)) * clean_wave(rng, o, rng.uniform(-160, 80), 0., ch); a = int(rng.integers(-TOT * N, L)); lo, hi = max(0, a), min(L, a + len(w)); x[lo:hi] += w[lo - a:hi - a]
    for _ in range(carriers): x += amp(rng.uniform(-15, 5)) * np.exp(2j * np.pi * (rng.uniform(-110, 100) * np.arange(L) / FS + rng.random()))
    return x * 10**rng.uniform(-2, 2), data, t0, f0

def blank(x):
    """Weight samples by 1/power where short-time power jumps above its median (inverse-variance weighting)."""
    p = np.convolve(np.abs(x)**2, np.ones(9) / 9, "same"); r = p / np.median(p); w = np.where(r > 3.5, 1 / r, 1.)
    return x * w, w

def receive(x, R=1, K=10, blanker=True, norm=True, driftmax=.03):
    """-> list of (start, freq, pair metric coherent, pair metric noncoherent) in tone order"""
    x, w = blank(x) if blanker else (x, np.ones(len(x)))
    x = x / np.sqrt(np.median(np.abs(np.fft.fft(x[:len(x) // N * N].reshape(-1, N), axis=1))**2) / np.log(2) / N)
    sp = np.concatenate([SP + r * TOT for r in range(R)]); dp = np.concatenate([DP + r * TOT for r in range(R)]); sc = np.tile(SC, R)
    tot = TOT * R; n = tot * N; NF = 512; fb = np.fft.fftfreq(NF, 1 / FS); t = np.arange(n) / FS
    starts = np.arange(0, SLACK * N + 1, N // 4)
    tpl = np.exp(-2j * np.pi * np.outer(sc, np.arange(N)) / N)
    P = np.abs(np.fft.fft(x[(starts[:, None] + sp[None] * N)[..., None] + np.arange(N)] * tpl, NF, axis=2))**2 / N     # [start, symbol, bin]
    if norm:                                    # compare each sync tone with the average power around it
        h = 64; c = np.cumsum(np.concatenate([P[..., -h:], P, P[..., :h + 1]], 2), 2); P = P / (.5 + (c[..., 2 * h + 1:] - c[..., :-2 * h - 1])[..., :NF] / (2 * h + 1))
    dstep = .8 * BAUD / (tot / BAUD); nd = int(np.ceil(driftmax / dstep)); dr = np.arange(-nd, nd + 1) * dstep; tm = (sp + .5) / BAUD
    S = np.stack([sum(np.roll(P[:, i], -int(round(d * tm[i] * NF / FS)), 1) for i in range(len(sp))) for d in dr])
    S[:, :, (fb < -22 * BAUD) | (fb > 6 * BAUD)] = 0; W = S.max(0); D = S.argmax(0); out = []
    for _ in range(K):
        a, b = np.unravel_index(W.argmax(), W.shape); st, f, d = starts[a], fb[b], dr[D[a, b]]
        W[max(0, a - 3):a + 4, (np.arange(b - 5, b + 6)) % NF] = 0
        for st2, fr, f2, d2 in B.fine(x, st, f, d, sp, sc, BAUD):
            Y = B.demod(x, st2, fr, f2, d2, dp, n, tot, t, FS); q = x[st2:st2 + n] * np.exp(-2j * np.pi * (f2 * t[:len(x) - st2] + d2 * t[:len(x) - st2]**2 / 2))
            q = np.pad(q, (0, n - len(q))).reshape(tot, N); F = np.fft.fft(q, axis=1) / np.sqrt(N); pw = np.abs(F)**2
            nv = np.maximum(np.median(pw, 1) / np.log(2), 1e-3)                     # noise in each symbol
            wm = np.pad(w[st2:st2 + n], (0, max(0, n - len(w) + st2))).reshape(tot, N).mean(1)
            z = pw[sp, sc] / nv[sp]; A2 = np.clip((z - 1).mean() / (wm[sp]**2 / nv[sp]).mean(), .3, 1e4)      # signal level from sync tones
            a = np.sqrt(A2 / nv[dp]) * wm[dp]; Y = Y / np.sqrt(nv[dp])[:, None]
            a0, a1, y0, y1 = a[0::2, None, None], a[1::2, None, None], Y[0::2, :, None], Y[1::2, None, :]
            co = np.abs(a0 * y0 + a1 * y1)**2 / (1 + a0**2 + a1**2); nc = np.abs(a0 * y0)**2 / (1 + a0**2) + np.abs(a1 * y1)**2 / (1 + a1**2)
            out.append((st2, f2, *(m.reshape(R, 38, 16, 16).sum(0) for m in (co, nc))))
    return out

def trial(rng, snr, rx={}, **ch):
    global CODE
    CODE = CODE or NB(8, 38, 19, 2., 1); x, data, t0, f0 = make(rng, snr, **ch); c = receive(x, ch.get("R", 1), **rx)
    hit = any(abs(s - t0) < .3 * N and abs(f - f0) < .35 * BAUD + abs(ch.get("curve", 0)) + abs(ch.get("jump", 0)) for s, f, *_ in c)
    i = np.arange(16); lm = np.array([m[np.arange(38)[:, None, None], (i ^ data[0::2, None])[:, :, None], (i ^ data[1::2, None])[:, None, :]].reshape(38, 256) for q in c for m in q[2:]])
    g = CODE.decode_zero(lm, 30); return hit, g.any(), CODE.converged - g.sum(), len(lm)

AW, MO = [("awgn", s) for s in (-23., -22., -21., -20.)], [("moderate", s) for s in (-20., -18., -16., -14.)]
TESTS = {"baseline": {}, "crashes 1/s": dict(crash=1.), "crashes 3/s": dict(crash=3.), "crashes 3/s, no blanker": dict(crash=3., rx=dict(blanker=False)),
 "phase jumps 20 deg": dict(glitch=.35), "phase jumps 60 deg": dict(glitch=1.05), "phase random": dict(glitch=6.),
 "frequency bow 0.5 Hz": dict(curve=.5), "frequency bow 1.5 Hz": dict(curve=1.5), "frequency step 0.5 Hz": dict(jump=.5), "frequency step 2 Hz": dict(jump=2.),
 "2 carriers": dict(carriers=2), "load 5": dict(load=5), "load 15": dict(load=15), "load 30": dict(load=30), "load 15, raw sync": dict(load=15, rx=dict(norm=False)), "load 15, K=40": dict(load=15, rx=dict(K=40)),
 "noise only": dict(noise_only=True, rx=dict(K=60))}
def job(a):
    name, ch, s, r, n = a; rng = np.random.default_rng([zlib.crc32(ch.encode()), int(-s * 10), r])       # same noise seeds for every test
    return a, np.sum([trial(rng, s, ch=ch, **TESTS[name]) for _ in range(n)], 0)
if __name__ == "__main__":
    out, procs, tr, names = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4:]; T = {}
    pts = lambda n: [("awgn", -21.)] if "only" in n else [("awgn", -22.), ("awgn", -21.), ("moderate", -18.), ("moderate", -16.)] if "load" in n or "carr" in n else AW + MO
    with Pool(procs) as p:
        for a, v in p.imap_unordered(job, [(n, c, s, r, 10) for n in names for c, s in pts(n) for r in range(tr // 10)]): T.setdefault(a[0], {}).setdefault(f"{a[1]} {a[2]}", np.zeros(4))[:] += v
    for n in names: print(f"{n:26}" + "".join(f"{100*T[n][f'{c} {s}'][1]/tr:6.0f}" for c, s in pts(n)) + "   sync" + "".join(f"{100*T[n][f'{c} {s}'][0]/tr:5.0f}" for c, s in pts(n)) + f"   wrong words {sum(v[2] for v in T[n].values()):.0f}/{sum(v[3] for v in T[n].values()):.0f}", flush=True)
    json.dump({n: {k: v.tolist() for k, v in d.items()} for n, d in T.items()}, open(out, "w"), indent=1)
