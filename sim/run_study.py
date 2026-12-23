"""Runs the ASTR design study; prints results and writes sim/results.json."""
import json, zlib, numpy as np
from multiprocessing import Pool
from astr_sim import *
from hf_channel import hf_channel, CONDITIONS

CHS = ["awgn", "good", "moderate", "poor"]
CODES = {}
def code(name):
    if name not in CODES: CODES[name] = {"bin": lambda: Binary(288, 144), "gf": lambda: GF16(72, 36)}[name]()
    return CODES[name]

def rep_fer(rng, snr, baud, ch, R, F=400):
    """GF16 code, R bursts through independent fades, metrics summed."""
    c = code("gf"); ok = 0
    for _ in range(F // 200):
        tx = rng.integers(0, 16, (200, 72)); tot = 0
        for _ in range(R):
            Y, A = channel(rng, tx, 16, snr, baud, ch); tot = tot + sym_metric(Y, A, 1, CH[ch] is not None)
        ok += c.decode_zero(np.take_along_axis(tot, np.arange(16) ^ tx[..., None], 2)).sum()
    return 1 - ok / F

def wave_fer(rng, snr, ch, F=60):
    """Independent check: real 8 kHz audio through the Mondrian/Rembrandt channel."""
    FS, N = 8000, 1600; c = code("gf"); A = 10**((snr + REF - 10 * np.log10(5)) / 20)
    tx = rng.integers(0, 16, (F, 72)); Y = np.empty((F, 72, 16), complex); n = np.arange(N)
    ref = np.exp(-2j * np.pi * (1000 + 5 * np.arange(16))[:, None] * n / FS)
    for i in range(F):
        x = np.cos(np.cumsum(2 * np.pi * np.repeat(1000 + 5 * tx[i], N) / FS))
        fd, dl = CONDITIONS[ch]
        y = hf_channel(x, snr - 10 * np.log10(3000 / 2500), fd, dl, seed=int(rng.integers(1 << 31)), psig=.5)
        Y[i] = y.reshape(72, N) @ ref.T
    sig = np.sqrt(N * .5 / 10**(snr / 10) * (FS / 2) / 2500)   # noise rms after correlation
    lm = sym_metric(Y / sig, A, 1, CH[ch] is not None)
    return 1 - c.decode_zero(np.take_along_axis(lm, np.arange(16) ^ tx[..., None], 2)).mean()

def job(a):
    name, kind, kw, ch, tgt = a
    rng = np.random.default_rng(zlib.crc32(repr(a).encode()))
    if kind == "dt": f = lambda s: dt_fer(rng, snr=s, ch=ch, F=1000, **kw)
    elif kind == "code": f = lambda s: code_fer(rng, code(kw["c"]), 16, s, kw["baud"], ch, kw.get("L", 1), F=400)
    elif kind == "rep": f = lambda s: rep_fer(rng, s, kw["baud"], ch, kw["R"])
    elif kind == "wave": f = lambda s: wave_fer(rng, s, ch, 100)
    elif kind == "sync": f = lambda s: 1 - sync_pd(rng, snr=s, ch=ch, **kw)
    return name, ch, tgt, round(threshold(f, 1 - tgt), 1)

J = []
def add(name, kind, chs=CHS, tgts=(.5, .9), **kw): J.extend((name, kind, kw, c, t) for c in chs for t in tgts)
add("val FT8 bound (pub -20.8)", "dt", ["awgn"], (.5,), k=91, M=8, S=58, baud=6.25, L=2)
for n, T in (("15 (pub -20.7)", .060), ("30 (pub -24.2)", .140), ("60 (pub -28.1)", .324)):
    add(f"val FST4-{n} bound L4", "dt", ["awgn"], (.5,), k=101, M=4, S=120, baud=1 / T, L=4)
# head to head: same 144 bits, same energy and time; FST4-style 4-FSK block detection vs more tones
for T in (14.4, 28.8, 57.6):
    for M, S, Ls in ((4, 144, (1, 2, 4)), (8, 96, (1, 2)), (16, 72, (1, 2))):
        for L in Ls: add(f"bound {T}s {M:2}FSK {S/T:5.2f}Bd L{L}", "dt", k=144, M=M, S=S, baud=S / T, L=L)
add("bound 14.4s 64FSK  3.33Bd L1", "dt", k=144, M=64, S=48, baud=48 / 14.4)
for T in (14.4, 28.8, 57.6): add(f"code  {T}s 16FSK GF16 L1", "code", c="gf", baud=72 / T)
add("code  14.4s 16FSK GF16 L2", "code", c="gf", baud=5., L=2)
add("code  14.4s 16FSK binary LDPC L1", "code", c="bin", baud=5.)
add("code  14.4s 16FSK GF16 L1 audio check", "wave", ["awgn", "moderate"], (.5,), c="gf")
for R in (2, 4): add(f"code  14.4s 16FSK GF16 x{R} repeats", "rep", baud=5., R=R)
for k in (64, 96): add(f"bound 14.4s 16FSK k={k} L1", "dt", k=k, M=16, S=72, baud=5.)

if __name__ == "__main__":
    import sys
    if len(sys.argv) > 1: J = [j for j in J if sys.argv[1] in j[0]]      # usage: run_study.py [name filter] [procs]
    T = {}; names = list(dict.fromkeys(j[0] for j in J)); need = {n: sum(j[0] == n for j in J) for n in names}
    print(f"{'':38}" + "".join(f"{c[:4]+' '+str(t)+'%':>10}" for c in CHS for t in (50, 90)))
    with Pool(int(sys.argv[2]) if len(sys.argv) > 2 else 12) as p:
        for n, c, t, v in p.imap_unordered(job, J, chunksize=1):
            d = T.setdefault(n, {}); d[f"{c} {int(t*100)}%"] = v
            if len(d) == need[n]:
                print(f"{n:38}" + "".join(f"{d.get(f'{c} {t}%',''):>10}" for c in CHS for t in (50, 90)), flush=True)
                json.dump(T, open("sim/results_study" + ("_" + sys.argv[1].replace(" ", "_") if len(sys.argv) > 1 else "") + ".json", "w"), indent=1)
