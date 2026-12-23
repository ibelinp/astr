"""Fully blind ASTR chain: random start time, frequency, drift, fading -> search -> refine -> GF16 decode.
The receiver is told nothing about the burst, and uses one universal metric for all channels.
Complex baseband at 64 samples/symbol. A 'layout' is (sync symbols per block, number of blocks);
blocks are spread evenly from the start to the end of the burst. Lc = symbols combined coherently."""
import sys, json, zlib, itertools, numpy as np
from multiprocessing import Pool
from astr_sim import *
N = 64; K16 = np.arange(16)
from nbcode import NB, pair_metrics

def costas(n, count, seed=3):
    rng = np.random.default_rng(seed); out = []
    while len(out) < count:
        p = rng.permutation(n)
        if all(len(set(p[d:] - p[:-d])) == n - d for d in range(1, n)): out.append(p * (15 // (n - 1)))
    return out

def frame(per, nb, nd=72):
    """symbol positions of sync blocks and data"""
    tot = per * nb + nd
    st = [0] if nb == 1 else [round(i * (tot - per) / (nb - 1)) for i in range(nb)]
    sp = np.concatenate([np.arange(s, s + per) for s in st])
    return tot, sp, np.setdiff1d(np.arange(tot), sp), np.concatenate(costas(per, nb))

def fine(x, st, f, d, sp, sc, baud):
    """Fine time, frequency and drift from coherent sync groups. The Costas tones span the whole signal, so phase
    across tones measures time to about 1/100 symbol, which 2-symbol detection needs. Returns two hypotheses:
    from 4-symbol groups (fast fading) and 8-symbol groups (steady)."""
    n = np.arange(N); ds = np.arange(-8, 9); ds = ds[(st + ds >= 0)]; fs = baud * N
    seg = x[(st + ds)[:, None, None] + (sp * N)[None, :, None] + n]
    tt = (sp[:, None] * N + n) / fs; tm = (sp + .5) / baud
    z = (seg * np.exp(-2j * np.pi * (sc[:, None] * n / N + f * tt + d * tt * tt / 2))).sum(2)          # [time, sync symbol]
    fr = np.array([-1 / 3, 0, 1 / 3]); df = np.linspace(-.12, .12, 17) * baud; dd = np.linspace(-1, 1, 7) * .6 * baud / tm[-1]**1 / 5
    z = z[:, None] * np.exp(-2j * np.pi * fr[:, None] * sc / N)                                         # [time, frac, symbol]
    rot = np.exp(-2j * np.pi * (df[:, None, None] * tm + dd[None, :, None] * (tm * tm - tm * tm[-1]) / 2)).reshape(-1, len(sp))
    out = []
    for L in (4, 8):
        e = sum(np.abs(np.einsum("tfs,hs->tfh", z[..., i:i + L], rot[:, i:i + L]))**2 for i in range(0, len(sp), L))
        a, b, c = np.unravel_index(e.argmax(), e.shape); u, v = divmod(c, len(dd))
        out.append((st + ds[a], fr[b], f + df[u] - dd[v] * tm[-1] / 2, d + dd[v]))
    return out

def demod(x, st, frac, f, d, dp, n, tot, t, fs):
    y = x[st:st + n]; y = y * np.exp(-2j * np.pi * (f * t[:len(y)] + d * t[:len(y)]**2 / 2))
    y = np.pad(y, (0, n - len(y))).reshape(tot, N)[dp]
    return np.fft.fft(y, axis=1)[:, :16] / np.sqrt(N) * np.exp(-2j * np.pi * frac * K16 / N)

def trial(rng, snr, baud, ch, per, nb, Lc, code, K, driftmax, R=1, slack=40):
    """R > 1: the identical burst is sent R times back to back; sync and data energy are combined."""
    pair = isinstance(code, NB) and code.m == 8; ND = 2 * code.n if pair else 72
    tot, sp, dp, sc = frame(per, nb, ND); fs = baud * N
    A = 10**((snr + REF - 10 * np.log10(baud)) / 20)
    data = rng.integers(0, 16, ND); tones = np.zeros(tot, int); tones[sp] = sc; tones[dp] = data
    one = tot; tones = np.tile(tones, R); sp = np.concatenate([sp + r * one for r in range(R)]); sc = np.tile(sc, R)
    dp = np.concatenate([dp + r * one for r in range(R)]); tot = one * R
    L = (tot + slack + 2) * N; n = tot * N
    t = np.arange(n) / fs; ph = 2 * np.pi * np.cumsum(np.repeat(tones, N)) / N
    f0 = rng.uniform(-20, 4) * baud; dr = rng.uniform(-driftmax, driftmax)
    s = np.exp(1j * (ph + 2 * np.pi * (f0 * t + dr * t * t / 2)))
    if CH[ch]:
        spd, tau = CH[ch]; q = 8
        g = [np.repeat(tap(rng, 1, n // q, q / fs, spd)[0], q) for _ in range(2)]
        d = tau * fs; F = np.fft.fft(s); s2 = np.fft.ifft(F * np.exp(-2j * np.pi * np.fft.fftfreq(n) * d))
        s = (g[0] * s + g[1] * s2) / np.sqrt(2)
    t0 = rng.uniform(0, slack) * N; i0 = int(t0)
    x = (rng.standard_normal(L) + 1j * rng.standard_normal(L)) / np.sqrt(2)
    x[i0:i0 + n] += A / np.sqrt(N) * s
    # ---- search: dechirp each coherent segment with its sync tones, FFT over base frequency
    NF = 1024 if Lc > 2 else 512
    seg = [(sp[i], sc[i:i + Lc]) for i in range(0, len(sp), Lc)]
    starts = np.arange(0, slack * N + 1, N // 4)
    tpl = [np.exp(-2j * np.pi * np.outer(c, np.arange(N)) / N).ravel() for _, c in seg]
    P = np.stack([np.abs(np.fft.fft(x[(starts + p * N)[:, None] + np.arange(len(tp))] * tp, NF, axis=1))**2 / len(tp)
                  for (p, _), tp in zip(seg, tpl)])                      # [seg, start, bin]
    fb = np.fft.fftfreq(NF, 1 / fs)
    T = tot / baud; dstep = max(.8 * baud / Lc / T, 1e-9); nd_ = int(np.ceil(driftmax / dstep)) if nb * R > 1 else 0
    drifts = np.arange(-nd_, nd_ + 1) * dstep
    mid = np.array([p + Lc / 2 for p, _ in seg]) / baud
    S = np.stack([sum(np.roll(P[i], -int(round(d * mid[i] * NF / fs)), 1) for i in range(len(seg))) for d in drifts])
    S[:, :, (fb < -22 * baud) | (fb > 6 * baud)] = 0                     # 28-tone wide search window
    cand = []; W = S.max(0); D = S.argmax(0); wt, wf = 3, max(2, int(.6 * baud / Lc * NF / fs) + 1)
    for _ in range(K):
        a, b = np.unravel_index(W.argmax(), W.shape); cand.append((starts[a], fb[b], drifts[D[a, b]]))
        ff = (np.arange(b - wf, b + wf + 1)) % NF; W[max(0, a - wt):a + wt + 1, ff] = 0
    # ---- refine each candidate on the sync symbols, then demodulate and decode
    lms = []; hit = False
    for (st, f, d) in cand:
        best = (-1,)
        for ds in (-8, -4, 0, 4, 8):
            for df in np.arange(-2, 3) * .15 * baud / Lc:
                for dd in ((-.35, 0, .35) if nb * R > 1 else (0,)):
                    v = 0
                    for (p, _), tp in zip(seg, tpl):
                        j = st + ds + p * N
                        if j < 0: continue
                        tt = p / baud + np.arange(len(tp)) / fs
                        v += abs(np.vdot(np.exp(2j * np.pi * ((f + df) * tt + (d + dd * dstep) * tt * tt / 2)), x[j:j + len(tp)] * tp))**2 / len(tp)
                    if v > best[0]: best = (v, st + ds, f + df, d + dd * dstep)
        _, st, f, d = best; st = max(0, st)
        if pair: lms += [demod(x, *h, dp, n, tot, t, fs) for h in fine(x, st, f, d, sp, sc, baud)]
        hit |= abs(st - t0) < .3 * N and abs(f - f0) < .35 * baud
        if not pair: lms.append(demod(x, st, 0., f, d, dp, n, tot, t, fs))
    if pair:
        Y = np.array(lms).reshape(len(lms) * R, ND, 16)
        ms = [m.reshape(len(lms), R, ND // 2, 256).sum(1) for m in pair_metrics(Y, A, np.broadcast_to(data, (len(Y), ND)))]
        return hit, code.decode_zero(ms[0], 30).any() or code.decode_zero(ms[1], 30).any()
    lm = (np.abs(np.array(lms))**2 * A * A / (1 + A * A)).reshape(len(lms), R, 72, 16).sum(1)
    lm = np.take_along_axis(lm, np.broadcast_to((K16 ^ data[:, None])[None], lm.shape), 2)
    return hit, code.decode_zero(lm, 40).any()

def point(a):
    snr, baud, ch, per, nb, Lc, K, dm, R, F, seed = a
    rng = np.random.default_rng(zlib.crc32(repr(a).encode())); code = GF16(72, 36)
    r = np.array([trial(rng, snr, baud, ch, per, nb, Lc, code, K, dm, R) for _ in range(F)])
    return a, r.sum(0), F

def cross(xs, ys, t):
    for (x0, y0), (x1, y1) in zip(zip(xs, ys), zip(xs[1:], ys[1:])):
        if y0 < t <= y1: return x0 + (t - y0) / (y1 - y0) * (x1 - x0)
    return float("nan")

def sweep(configs, F=50, reps=4, procs=16):
    """configs: list of (label, baud, ch, per, nb, Lc, K, driftmax, R, snrs)"""
    jobs = [((s,) + c[1:9] + (F, r)) for c in configs for s in c[9] for r in range(reps)]
    acc = {}
    with Pool(procs) as p:
        for a, r, f in p.imap_unordered(point, jobs):
            v = acc.setdefault(a[:9], np.zeros(3)); v[:2] += r; v[2] += f
    out = []
    for c in configs:
        v = np.array([acc[(s,) + c[1:9]] for s in c[9]]); sy, de = v[:, 0] / v[:, 2], v[:, 1] / v[:, 2]
        tot = (c[3] * c[4] + 72) * c[8]
        o = dict(label=c[0], dur=tot / c[1], ch=c[2], K=c[6], drift=c[7], R=c[8], snrs=list(map(float, c[9])), sync=sy.round(3).tolist(), decode=de.round(3).tolist(),
                 s50=cross(c[9], sy, .5), d50=cross(c[9], de, .5), d90=cross(c[9], de, .9))
        out.append(o)
        norm = 10 * np.log10(tot / 80)
        print(f"{c[0]:22} {c[2]:9} K={c[6]:3} {o['dur']:5.1f}s sync50 {o['s50']:6.1f} decode50 {o['d50']:6.1f} decode90 {o['d90']:6.1f} | at equal 16 s energy: {o['d50']+norm:6.1f} {o['d90']+norm:6.1f}", flush=True)
    return out
