"""ASTR link-level simulator (numpy/scipy only).

SNR is always referenced to 2500 Hz: SNR = Es/N0 + 10log10(baud) - 34 dB.
Data symbols are simulated at correlator-output level with perfect sync (so
results are optimistic); sync detection is simulated separately.

 - dt_fer():   random-coding (dependence-testing) bound, no specific code
 - Binary/GF(16) LDPC decoders: practical codes
 - Watterson-style fading: two equal Rayleigh taps, Gaussian Doppler spectrum
"""
import numpy as np
from scipy.special import i0e

REF = 10 * np.log10(2500)
CH = {"awgn": None, "good": (0.1, 0.5e-3), "moderate": (0.5, 1e-3), "poor": (1.0, 2e-3)}
# (2-sigma Doppler spread in Hz, differential delay in s): ITU-R mid-latitude style

def logi0(x): return np.log(i0e(x)) + x

def lse(x, axis):
    m = x.max(axis=axis, keepdims=True)
    return np.squeeze(m, axis) + np.log(np.exp(x - m).sum(axis=axis))

def tap(rng, F, n, dt, spread):
    """Complex Gaussian process, unit power, Gaussian spectrum, 2 sigma = spread."""
    N = 1
    while N * dt < max(2 * n * dt, 40 / spread): N *= 2
    f = np.fft.fftfreq(N, dt)
    s = np.exp(-f**2 / (4 * (spread / 2)**2)); s /= np.sqrt((s**2).sum())
    w = (rng.standard_normal((F, N)) + 1j * rng.standard_normal((F, N))) / np.sqrt(2)
    return (np.fft.ifft(w * s, axis=1) * N)[:, :n]

def channel(rng, tx, M, snr, baud, ch="awgn", chips=16):
    """tx [F,S] tone indices -> unit-noise correlator outputs Y [F,S,M], amplitude A.
    h=1 CPFSK keeps the same phase reference in every symbol."""
    F, S = tx.shape
    A = 10**((snr + REF - 10 * np.log10(baud)) / 20)
    Y = (rng.standard_normal((F, S, M)) + 1j * rng.standard_normal((F, S, M))) / np.sqrt(2)
    if CH[ch] is None:
        ph = np.exp(2j * np.pi * rng.random((F, 1, 1)))
        Y += A * ph * (np.arange(M) == tx[..., None])
        return Y, A
    spread, tau = CH[ch]
    dt = 1 / (baud * chips)
    a, b = (tap(rng, F, S * chips, dt, spread).reshape(F, S, chips) for _ in range(2))
    g = (a + b * np.exp(-2j * np.pi * tx * baud * tau)[..., None]) / np.sqrt(2)
    # leakage into tone m from transmitted tone k
    G = np.fft.fft(g, axis=2) / chips                 # bin d = offset (m-k)
    d = (np.arange(M) - tx[..., None])
    ok = np.abs(d) < chips // 2
    Y += A * np.take_along_axis(G, d % chips, axis=2) * ok
    return Y, A

def sym_metric(Y, A, L=1, fading=False):
    """Log-likelihood per symbol per tone [F,S,M], from L-symbol noncoherent blocks."""
    F, S, M = Y.shape
    if L == 1:
        r = np.abs(Y)
        return r**2 * A * A / (1 + A * A) if fading else logi0(2 * A * r)
    out = np.zeros((F, S, M))
    for s in range(0, S, L):
        l = min(L, S - s)
        z = Y[:, s].reshape((F, M) + (1,) * (l - 1))
        for j in range(1, l):
            z = z + Y[:, s + j].reshape((F,) + (1,) * j + (M,) + (1,) * (l - 1 - j))
        if fading: m = np.abs(z)**2 * A * A / (1 + l * A * A)
        else: m = logi0(2 * A * np.abs(z))
        for j in range(l):
            ax = tuple(1 + i for i in range(l) if i != j)
            mm = np.moveaxis(m, 1 + j, 1).reshape(F, M, -1)
            out[:, s + j] = lse(mm, 2)
    return out

def dt_fer(rng, k, M, S, snr, baud, ch="awgn", L=1, F=4000):
    """DT bound using joint L-symbol block density. S must be a multiple of L."""
    tot = []
    while sum(map(len, tot)) < F:
        f = min(F, 200 if L > 2 else 1000)
        tx = rng.integers(0, M, (f, S)); Y, A = channel(rng, tx, M, snr, baud, ch)
        info = np.zeros(f)
        for s in range(0, S, L):
            z = Y[:, s]
            for j in range(1, L): z = (z[:, :, None] + Y[:, s + j][:, None, :]).reshape(f, -1)
            idx = np.zeros(f, int)
            for j in range(L): idx = idx * M + tx[:, s + j]
            m = np.abs(z)**2 * A * A / (1 + L * A * A) if CH[ch] else logi0(2 * A * np.abs(z))
            info += m[np.arange(f), idx] - lse(m, 1) + L * np.log(M)
        tot.append(info / np.log(2))
    i = np.concatenate(tot)[:F]
    return np.minimum(1, 2.0**np.minimum(0, -(i - (k - 1)))).mean()

# ---------------------------------------------------------------- LDPC codes
def peg(n, m, dv, seed=1):
    """Progressive edge growth; returns edge list (var, chk) sorted by var."""
    rng = np.random.default_rng(seed)
    dv = np.broadcast_to(dv, n)
    V = [[] for _ in range(n)]; C = [[] for _ in range(m)]
    for v in np.argsort(dv, kind="stable"):
        for e in range(dv[v]):
            seen = set(V[v]); front = set(V[v]); cand = set(range(m)) - seen
            while e and front:
                vs = {u for c in front for u in C[c]}
                nxt = {c for u in vs for c in V[u]} - seen
                if not nxt or not (cand - nxt): break
                seen |= nxt; cand -= nxt; front = nxt
            cand = list(cand); dg = np.array([len(C[c]) for c in cand])
            c = cand[rng.choice(np.flatnonzero(dg == dg.min()))]
            V[v].append(c); C[c].append(v)
    return np.array([(v, c) for v in range(n) for c in V[v]])

def pad_index(keys, n):
    lists = [np.flatnonzero(keys == i) for i in range(n)]
    w = max(map(len, lists)); E = len(keys)
    return np.array([list(l) + [E] * (w - len(l)) for l in lists])

class Binary:
    def __init__(s, n, k, dv=3, seed=1):
        e = peg(n, n - k, dv, seed); s.v, s.c = e.T; s.n = n; s.bits = 1
        s.ci = pad_index(s.c, n - k); s.vi = pad_index(s.v, n)
    def decode_zero(s, llr, iters=60):
        """Sum-product; True where the all-zero word is recovered."""
        F = len(llr); E = len(s.v); q = llr[:, s.v]; good = np.zeros(F, bool); act = np.arange(F)
        for _ in range(iters):
            t = np.concatenate([np.tanh(np.clip(q, -30, 30) / 2), np.ones((len(q), 1))], 1)[:, s.ci]
            t = np.where(np.abs(t) < 1e-9, 1e-9, t)
            x = np.clip(t.prod(2, keepdims=True) / t, -1 + 1e-12, 1 - 1e-12)
            r = np.zeros((len(q), E + 1)); r[:, s.ci] = 2 * np.arctanh(x); r[:, E] = 0
            post = llr[act] + r[:, s.vi].sum(2)
            hard = np.concatenate([(q := post[:, s.v] - r[:, :E]) * 0 + (post[:, s.v] < 0), np.zeros((len(q), 1))], 1)
            done = (hard[:, s.ci].sum(2) % 2 == 0).all(1)
            good[act[done]] = (post[done] > 0).all(1)
            act = act[~done]; q = q[~done]
            if not len(act): break
        return good

EXP = [1]
for _ in range(14): EXP.append((EXP[-1] << 1) ^ (0x13 if EXP[-1] & 8 else 0))
LOG = {v: i for i, v in enumerate(EXP)}
MUL = np.array([[0 if not a or not b else EXP[(LOG[a] + LOG[b]) % 15] for b in range(16)] for a in range(16)])
HAD = np.array([[(-1)**bin(a & b).count("1") for b in range(16)] for a in range(16)], float)

class GF16:
    """Nonbinary LDPC over GF(16): one code symbol per 16-FSK tone."""
    def __init__(s, n, k, dv=2, seed=1):
        e = peg(n, n - k, dv, seed); s.v, s.c = e.T; s.n = n
        rng = np.random.default_rng(seed + 99); h = rng.integers(1, 16, len(e))
        s.perm = MUL[h]                       # perm[e, x] = h*x
        s.inv = np.argsort(s.perm, 1)
        s.ci = pad_index(s.c, n - k); s.vi = pad_index(s.v, n); s.h = h
    def decode_zero(s, lm, iters=60):
        F = len(lm); E = len(s.v); lm = lm - lm.max(2, keepdims=True)
        good = np.zeros(F, bool); act = np.arange(F); q = lm[:, s.v]; er = np.arange(E)[:, None]
        for _ in range(iters):
            p = np.exp(q - q.max(2, keepdims=True)); p /= p.sum(2, keepdims=True)
            w = p[:, er, s.inv] @ HAD
            w = np.concatenate([w, np.ones((len(w), 1, 16))], 1)[:, s.ci]
            w = np.where(np.abs(w) < 1e-9, 1e-9, w)
            x = np.clip(w.prod(2, keepdims=True) / w, -1, 1) @ HAD / 16
            r = np.zeros((len(p), E + 1, 16)); r[:, s.ci] = np.log(np.maximum(x, 1e-12)); r[:, E] = 0
            r[:, :E] = r[:, :E][:, er, s.perm]
            post = lm[act] + r[:, s.vi].sum(2)
            q = post[:, s.v] - r[:, :E]
            hd = post.argmax(2)
            hv = np.concatenate([MUL[s.h, hd[:, s.v]], np.zeros((len(q), 1), int)], 1)
            done = (np.bitwise_xor.reduce(hv[:, s.ci], 2) == 0).all(1)
            good[act[done]] = (hd[done] == 0).all(1)
            act = act[~done]; q = q[~done]
            if not len(act): break
        return good

def code_fer(rng, code, M, snr, baud, ch="awgn", L=1, F=600):
    """Zero codeword + known random scrambler: equivalent to random data for a linear code."""
    m = int(np.log2(M)); ok = n = 0
    binary = isinstance(code, Binary); S = code.n // m if binary else code.n
    lab = (np.arange(M)[:, None] >> np.arange(m)) & 1
    while n < F:
        f = 200; tx = rng.integers(0, M, (f, S)); Y, A = channel(rng, tx, M, snr, baud, ch)
        # Gray vs natural labels are equivalent here (orthogonal tones), except for Doppler leakage
        lm = sym_metric(Y, A, L, CH[ch] is not None)
        x = np.arange(M) ^ tx[..., None]            # descramble: tone index -> code symbol
        lm = np.take_along_axis(lm, x, 2)
        if binary:
            perm = np.random.default_rng(7).permutation(code.n)
            llr = np.stack([lse(lm[..., lab[:, b] == 0], 2) - lse(lm[..., lab[:, b] == 1], 2) for b in range(m)], 2)
            g = code.decode_zero(llr.reshape(f, -1)[:, perm])
        else: g = code.decode_zero(lm)
        ok += g.sum(); n += f
    return 1 - ok / n

def threshold(fn, target=0.5, lo=-33., hi=-6.):
    """First SNR, scanning upward, where FER drops below target. nan = never reached by `hi`.
    (Scan rather than bisect: mismatched metrics can fail again at high SNR under fast fading.)"""
    s = lo
    while fn(s) > target:
        s += 1.5
        if s > hi: return float("nan")
    a, b = s - 1.5, s
    for _ in range(4):
        m = (a + b) / 2
        if fn(m) > target: a = m
        else: b = m
    return (a + b) / 2

# ---------------------------------------------------------------- sync
def sync_pd(rng, nsync, snr, baud=5.0, ch="awgn", cand=200, blocks=1, F=4000, band=2800, gap=32):
    """P(true burst passes a threshold giving `cand` noise candidates per 16 s of 2.8 kHz).
    Noncoherent energy sum over nsync symbols; grid 1/4 symbol by 1/2 bin, uniform residual offset."""
    cells = (16 * baud * 4) * (band / baud * 2)
    from scipy.stats import gamma
    thr = gamma.isf(cand / cells, nsync)
    A2 = 10**((snr + REF) / 10) / baud
    dt = rng.uniform(0, .125, F); df = rng.uniform(0, .25, F)     # fractions of symbol, bin
    loss = (1 - dt)**2 * np.sinc(df)**2
    if CH[ch] is None: g2 = np.ones((F, nsync))
    else:
        per = nsync // blocks; pos = np.concatenate([np.arange(per) + b * (per + gap) for b in range(blocks)])
        t = [tap(rng, F, pos[-1] + 1, 1 / baud, CH[ch][0])[:, pos] for _ in range(2)]
        g2 = np.abs((t[0] + t[1]) / np.sqrt(2))**2
    amp = np.sqrt(A2 * g2 * loss[:, None])
    n = (rng.standard_normal((F, nsync)) + 1j * rng.standard_normal((F, nsync))) / np.sqrt(2)
    return ((np.abs(amp + n)**2).sum(1) > thr).mean()
