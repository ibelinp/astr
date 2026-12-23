"""Nonbinary LDPC over GF(2^m), decoding by sum-product with Walsh-Hadamard transforms.
m=4: one code symbol per 16-FSK tone. m=8: one code symbol per PAIR of tones, which matches 2-symbol detection."""
import numpy as np
from astr_sim import peg, pad_index
POLY = {4: 0x13, 6: 0x43, 8: 0x11d}
def field(m):
    q = 1 << m; e = [1]
    for _ in range(q - 2):
        v = e[-1] << 1; e.append(v ^ POLY[m] if v & q else v)
    assert len(set(e)) == q - 1
    e = np.array(e); lg = np.zeros(q, int); lg[e] = np.arange(q - 1)
    M = e[(lg[:, None] + lg[None]) % (q - 1)]; M[0] = 0; M[:, 0] = 0
    H = np.array([[1.]])
    while len(H) < q: H = np.block([[H, H], [H, -H]])
    return M, H.astype(np.float32)
class NB:
    def __init__(s, m, n, k, dv=2., seed=1):
        """dv: average column weight between 2 and 3"""
        s.m, s.n, s.k, s.q = m, n, k, 1 << m; s.mul, s.H = field(m)
        d = np.full(n, 2); d[:round((dv - 2) * n)] = 3
        e = peg(n, n - k, d, seed); s.v, s.c = e.T
        s.h = np.random.default_rng(seed + 99).integers(1, s.q, len(e))
        s.perm = s.mul[s.h]; s.inv = np.argsort(s.perm, 1)
        s.ci = pad_index(s.c, n - k); s.vi = pad_index(s.v, n)
    def decode_zero(s, lm, iters=50):
        """True where the all-zero word is recovered (random scrambling makes this equivalent to random data)."""
        lm = (lm - lm.max(2, keepdims=True)).astype(np.float32); F = len(lm); E = len(s.v); er = np.arange(E)[:, None]
        good = np.zeros(F, bool); s.converged = 0; act = np.arange(F); x = lm[:, s.v]
        for _ in range(iters):
            p = np.exp(x - x.max(2, keepdims=True)); p /= p.sum(2, keepdims=True)
            w = np.concatenate([p[:, er, s.inv] @ s.H, np.ones((len(p), 1, s.q), np.float32)], 1)[:, s.ci]
            w = np.where(np.abs(w) < 1e-7, 1e-7, w)
            o = np.clip(w.prod(2, keepdims=True) / w, -1, 1) @ s.H / s.q
            r = np.zeros((len(p), E + 1, s.q), np.float32); r[:, s.ci] = np.log(np.maximum(o, 1e-9)); r[:, E] = 0
            r[:, :E] = r[:, :E][:, er, s.perm]
            post = lm[act] + r[:, s.vi].sum(2); x = post[:, s.v] - r[:, :E]; hd = post.argmax(2)
            hv = np.concatenate([s.mul[s.h, hd[:, s.v]], np.zeros((len(p), 1), int)], 1)
            done = (np.bitwise_xor.reduce(hv[:, s.ci], 2) == 0).all(1)
            if hasattr(s, "words"): s.words[act[done]] = hd[done]
            s.converged += int(done.sum())                       # valid codewords, right or wrong
            good[act[done]] = (hd[done] == 0).all(1); act = act[~done]; x = x[~done]
            if not len(act): break
        return good
def crc24(b):
    r = 0xB704CE
    for v in b:
        r ^= v << 16
        for _ in range(8): r = (r << 1) ^ (0x1864CFB if r & 0x800000 else 0)
    return r & 0xFFFFFF
class Codec(NB):
    """Real packets: 16 payload bytes + CRC-24 = 19 GF(256) symbols -> 38 code symbols -> 76 tones."""
    def __init__(s, seed=1):
        super().__init__(8, 38, 19, 2., seed); H = np.zeros((19, 38), int); H[s.c, s.v] = s.h; M = s.mul; piv = []
        for r in range(19):                      # Gauss-Jordan over GF(256)
            c = next(c for c in range(37, -1, -1) if c not in piv and H[r:, c].any()); k = r + np.flatnonzero(H[r:, c])[0]; H[[r, k]] = H[[k, r]]
            H[r] = M[np.flatnonzero(M[H[r, c]] == 1)[0], H[r]]
            for q in range(19):
                if q != r and H[q, c]: H[q] ^= M[H[q, c], H[r]]
            piv.append(c)
        s.par = np.array(piv); s.info = np.setdiff1d(np.arange(38), piv); s.G = H[:, s.info]
    def encode(s, payload):
        u = np.array(list(payload) + list(crc24(payload).to_bytes(3, "big"))); w = np.zeros(38, int); w[s.info] = u
        w[s.par] = np.bitwise_xor.reduce(s.mul[s.G, u], 1); return np.stack([w >> 4, w & 15], 1).ravel()
    def decode(s, lm, iters=30):
        """metrics [F,38,256] -> {row: payload bytes} for rows that pass parity and CRC"""
        s.words = np.full((len(lm), 38), -1); s.decode_zero(lm, iters); out = {}
        for i in np.flatnonzero(s.words[:, 0] >= 0):
            u = s.words[i, s.info]; b = bytes(u[:16].astype(np.uint8))
            if crc24(b) == int.from_bytes(bytes(u[16:].astype(np.uint8)), "big"): out[int(i)] = b
        return out

def pair_metrics(Y, A, a):
    """Y [F,S,16] -> two metric sets [F,S/2,256] for tone pairs: phase-coherent across the pair, and not.
    `a` = the transmitted tones, used only to descramble to the zero word."""
    F, S, M = Y.shape; y0, y1 = Y[:, 0::2], Y[:, 1::2]; g = lambda e, l: e * A * A / (1 + l * A * A)
    ix = (np.arange(16) ^ a[..., None]); y0 = np.take_along_axis(y0, ix[:, 0::2], 2); y1 = np.take_along_axis(y1, ix[:, 1::2], 2)
    co = g(np.abs(y0[..., :, None] + y1[..., None, :])**2, 2).reshape(F, S // 2, 256)
    nc = (g(np.abs(y0)**2, 1)[..., :, None] + g(np.abs(y1)**2, 1)[..., None, :]).reshape(F, S // 2, 256)
    return co, nc
def marginal(co):
    """pair metric -> per-tone metrics for a GF16 code"""
    F, P, _ = co.shape; z = co.reshape(F, P, 16, 16); m = z.max((2, 3), keepdims=True); e = np.exp(z - m)
    return np.log(np.maximum(np.stack([e.sum(3), e.sum(2)], 2), 1e-30)).reshape(F, 2 * P, 16)
