"""Realistic multi-signal receiver on real packets: removes steady carriers, blanks static, finds and decodes every burst,
subtracts what it decoded and looks again. Input: raw complex samples at 320 Hz; frequencies wrap around (a 320 Hz slice)."""
import numpy as np
from nbcode import Codec
import blind_sync as B
from stress import N, BAUD, FS, TOT, SP, DP, SC, blank
SEG = np.exp(-2j * np.pi * np.outer(SC, np.arange(N)) / N).astype(np.complex64); T_ = np.arange(TOT * N) / FS

def dehum(x, span=5., thr=12.):
    """Remove steady carriers: lines in the long spectrum far above the median of their surroundings (a burst fills 5 Hz per tone)."""
    X = np.fft.fft(x); p = np.abs(X)**2; w = max(8, int(span * len(x) / FS)); q = max(1, w // 24)
    m = np.array([np.median(np.take(p, np.arange(i - w, i + w), mode="wrap")) for i in range(0, len(p), q)]).repeat(q)[:len(p)]
    bad = np.convolve(p > thr * m / np.log(2), np.ones(5), "same") > 0
    X[bad] *= np.sqrt(np.minimum(1, m[bad] / p[bad])); return np.fft.ifft(X)

def search(x, K):
    st = np.arange(0, len(x) - N - TOT * N + 1, N // 4); NF = 512; h = 64      # x carries N samples of padding
    S = np.zeros((len(st), NF), np.float32)
    for i, p in enumerate(SP):
        P = np.abs(np.fft.fft(x[(st + p * N)[:, None] + np.arange(N)] * SEG[i], NF, axis=1))**2 / N
        c = np.cumsum(np.concatenate([P[:, -h:], P, P[:, :h + 1]], 1), 1); S += P / (.5 + (c[:, 2 * h + 1:] - c[:, :-2 * h - 1])[:, :NF] / (2 * h + 1))
    out = []; fb = np.fft.fftfreq(NF, 1 / FS)
    for _ in range(K):
        a, b = np.unravel_index(S.argmax(), S.shape); out.append((st[a], fb[b], S[a, b])); S[max(0, a - 3):a + 4, np.arange(b - 5, b + 6) % NF] = 0
    return out

def metrics(x, w, st, fr, f, d):
    q = x[st:st + TOT * N] * np.exp(-2j * np.pi * (f * T_ + d * T_**2 / 2)); F = np.fft.fft(q.reshape(TOT, N), axis=1) / np.sqrt(N); pw = np.abs(F)**2
    nv = np.maximum(np.median(pw, 1) / np.log(2), 1e-3); wm = w[st:st + TOT * N].reshape(TOT, N).mean(1)
    A2 = np.clip((pw[SP, SC] / nv[SP] - 1).mean() / (wm[SP]**2 / nv[SP]).mean(), .3, 1e4); a = np.sqrt(A2 / nv[DP]) * wm[DP]
    Y = F[DP, :16] * np.exp(-2j * np.pi * fr * np.arange(16) / N) / np.sqrt(nv[DP])[:, None]
    a0, a1, y0, y1 = a[0::2, None, None], a[1::2, None, None], Y[0::2, :, None], Y[1::2, None, :]
    return [(np.abs(a0 * y0 + a1 * y1)**2 / (1 + a0**2 + a1**2)).reshape(38, 256), (np.abs(a0 * y0)**2 / (1 + a0**2) + np.abs(a1 * y1)**2 / (1 + a1**2)).reshape(38, 256)]

def subtract(x, tones, st, fr, f, d):
    """Rebuild a decoded burst, fit its fine time and frequency on all 100 known tones, track its fading, remove it."""
    y = x[st:st + TOT * N]; n = np.arange(N); tm = (np.arange(TOT) + .5) / BAUD
    z = (y.reshape(TOT, N) * np.exp(-2j * np.pi * (tones[:, None] * n / N + (f * T_ + d * T_**2 / 2).reshape(TOT, N)))).sum(1)
    en = lambda dl, df: sum(abs((z[i:i + 5] * np.exp(-2j * np.pi * (dl * tones[i:i + 5] / N + df * tm[i:i + 5]))).sum())**2 for i in range(0, TOT, 5))
    dl, df = fr, 0.
    for sd, sf in ((.4, .3), (.1, .08), (.03, .02)):
        dl, df = max(((dl + a * sd, df + b * sf) for a in range(-3, 4) for b in range(-3, 4)), key=lambda q: en(*q))
    ph = np.exp(2j * np.pi * (np.repeat(tones, N) * (np.tile(n, TOT) + dl) / N + (f + df) * T_ + d * T_**2 / 2))
    k = np.hanning(2 * N + 1); g = np.convolve(y * ph.conj(), k, "same") / np.convolve(np.ones(len(y)), k, "same")
    x = x.copy(); x[st:st + TOT * N] = y - g * ph; return x

def receive(x, codec, K=16, passes=3, carriers=True, cancel=True):
    """-> {payload: (start, freq, pass)}"""
    if carriers: x = dehum(x)
    x, w = blank(x); x = x / np.sqrt(np.median(np.abs(np.fft.fft(x[:len(x) // N * N].reshape(-1, N), axis=1))**2) / np.log(2) / N); got = {}
    x, w = np.pad(x, (0, N)), np.pad(w, (0, N))        # room for the fine time search at the end
    for ps in range(passes if cancel else 1):
        H, M = [], []
        for st, f, _ in search(x, K):
            for h in B.fine(x, st, f, 0., SP, SC, BAUD):
                if h[0] + TOT * N > len(x): continue
                for m in metrics(x, w, *h): H.append(h); M.append(m)
        new = {}
        for i, b in sorted(codec.decode(np.array(M)).items()):
            if b not in got and b not in new: new[b] = H[i]
        for b, h in new.items():
            got[b] = (h[0], h[2], ps)
            if cancel:
                t = np.zeros(TOT, int); t[SP] = SC; t[DP] = codec.encode(b); x = subtract(x, t, *h)
        if not new: break
    return got
