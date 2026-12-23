"""Blind chain: repeats of one fast burst vs slower single bursts. usage: run_repeats.py channel driftmax procs"""
from blind_sync import *
if __name__ == "__main__":
    ch, dm, procs = sys.argv[1], float(sys.argv[2]), int(sys.argv[3])
    o = {"awgn": 0, "moderate": 2, "poor": 2}[ch]
    r = lambda lo: np.arange(lo, lo + (4.1 if ch == "awgn" else 8.1), 1. if ch == "awgn" else 2.) + o
    C = [("1 burst", 5., 1, r(-23)), ("2 repeats", 5., 2, r(-25)), ("4 repeats", 5., 4, r(-27)), ("half speed", 2.5, 1, r(-26)), ("quarter speed", 1.25, 1, r(-29))]
    json.dump(sweep([(n, b, ch, 8, 3, 1, 10, dm, R, s) for n, b, R, s in C], 20, 6, procs), open(f"sim/results_repeats_{ch}_{dm}.json", "w"), indent=1)
