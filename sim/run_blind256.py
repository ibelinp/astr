"""Blind chain with the GF(256) pair code: 128 bits + CRC-24, 24 sync + 76 data tones = 20.0 s. usage: channel repeats procs [info symbols: 19 full packet, 11 = 64 bits + CRC-24]"""
from blind_sync import *
CFG = {("awgn", 1): np.arange(-23.5, -20.9, .5), ("awgn", 4): np.arange(-28.5, -24.9, .7), ("moderate", 1): np.arange(-22, -12, 2.), ("moderate", 4): np.arange(-27, -20.9, 1.2),
       ("poor", 1): np.arange(-22, -12, 2.), ("poor", 4): np.arange(-27, -20.9, 1.2)}
C = None; KI = int(sys.argv[4]) if len(sys.argv) > 4 else 19
def job(a):
    global C
    s, ch, R, r, KI = a; C = C or NB(8, 38, KI, 2., 1); rng = np.random.default_rng([r, int(-s * 10), R, len(ch)])
    return s, sum(np.array(trial(rng, s, 5., ch, 8, 3, 1, C, 10, .03, R)).astype(int) for _ in range(20))
if __name__ == "__main__":
    ch, R, procs = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]); S = CFG[ch, R] - (19 - KI) * .25; T = {s: np.zeros(2) for s in S}
    with Pool(procs) as p:
        for s, v in p.imap_unordered(job, [(s, ch, R, r, KI) for s in S for r in range(8)]): T[s] += v / 160
    dec = [T[s][1] for s in S]
    o = dict(ch=ch, R=R, snrs=S.round(2).tolist(), sync=[round(float(T[s][0]), 3) for s in S], decode=np.round(dec, 3).tolist(), d50=round(float(cross(S, dec, .5)), 2), d90=round(float(cross(S, dec, .9)), 2))
    print(o); json.dump(o, open(f"sim/results_gf256_{ch}_x{R}{'' if KI == 19 else '_short'}.json", "w"))
