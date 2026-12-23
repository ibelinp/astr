from blind_sync import *
if __name__ == "__main__":
    A = np.arange(-23, -16.9, 1.); M = np.arange(-22, -9.9, 2.)
    L = [("8 start, Lc1", 8, 1, 1), ("8 start, Lc4", 8, 1, 4), ("8+8 ends, Lc1", 8, 2, 1), ("8+8 ends, Lc4", 8, 2, 4), ("8+8+8, Lc1", 8, 3, 1),
         ("8+8+8, Lc4", 8, 3, 4), ("8+8+8, Lc8", 8, 3, 8), ("4x4, Lc4", 4, 4, 4), ("4x6, Lc4", 4, 6, 4)]
    cfg = [(n, 5., ch, p, b, lc, 10, .03, 1, s) for ch, s in (("awgn", A), ("moderate", M)) for n, p, b, lc in L]
    json.dump(sweep(cfg, 50, 4), open("sim/results_sync.json", "w"), indent=1)
