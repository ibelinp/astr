"""Checks SPEC.md: an encoder written from the text, using only the tables printed there. Shares no code with the modem."""
import os, re
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
text = open(root + "/SPEC.md").read()
table = lambda n: re.search(r"<!-- table: %s -->\n```\n(.*?)\n```" % n, text, re.S)[1].splitlines()
white = bytes.fromhex(table("white")[0])
info = [int(v) for v in table("info")[0].split()]
parity = {int(l.split(":")[0]): [int(v, 16) for v in l.split(":")[1].split()] for l in table("parity")}
checks = [[(int(a), int(b, 16)) for a, b in re.findall(r"(\d+)\*([0-9a-f]{2})", l.split(":")[1])] for l in table("checks")]
sync = [[int(v) for v in l.split()] for l in table("sync")]
assert sorted(info + list(parity)) == list(range(38)) and len(checks) == 19 and all(len(c) == 4 for c in checks)

def mul(a, b):                                     # carry-less product, then reduce by 0x11D
    r = 0
    for i in range(8): r ^= (a << i) if b >> i & 1 else 0
    for i in range(14, 7, -1): r ^= (0x11D << (i - 8)) if r >> i & 1 else 0
    return r
def crc(data):
    r = 0xB704CE
    for bit in "".join(f"{b:08b}" for b in data):
        top = (r >> 23) ^ int(bit); r = (r << 1) & 0xFFFFFF
        if top: r ^= 0x864CFB
    return r
def tones(p):
    p = [a ^ b for a, b in zip(p, white)]; u = p + list(crc(p).to_bytes(3, "big")); w = [0] * 38
    for k, i in enumerate(info): w[i] = u[k]
    for i, g in parity.items():
        for a, b in zip(g, u): w[i] ^= mul(a, b)
    for c in checks:
        s = 0
        for i, h in c: s ^= mul(h, w[i])
        assert s == 0, "a parity check fails"
    n = [x for v in w for x in (v >> 4, v & 15)]
    return "".join("%x" % v for v in sync[0] + n[:38] + sync[1] + n[38:] + sync[2])
def callsign(c):
    c = (c if c[2:3].isdigit() else " " + c).ljust(6); A = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"; D = "0123456789"; v = 0
    for ch, s in zip(c, (" " + D + A, D + A, D, " " + A, " " + A, " " + A)): v = v * len(s) + s.index(ch)
    return v

assert crc(b"123456789") == 0x21CF02
n = 0
for l in open(root + "/vectors/frames.txt"):
    if l[0] != "#": p, t = l.split(); assert tones(bytes.fromhex(p)) == t, p; n += 1
assert callsign("ZZ9ZZZ") == 262177560 - 1
near = lambda x: int(x + 0.5)

# the fields of the position packets and the lists, as printed
def rows(name): return [[v.strip() for v in l.strip("|\n").split("|")] for l in text.split(f"<!-- table: {name} -->\n\n")[1].split("\n\n")[0].splitlines()[2:]]
LISTS = {k: v.split(", ") for k, v in rows("lists")}; BODY = {}
for t in (0, 1, 2, 8, 11):
    BODY[t] = []
    for bits, name, unit, lo, step, hi in rows(f"body {t}"):
        st = eval(step) if re.fullmatch(r"[0-9.]+(/[0-9]+)?", step) else None; places = max(len(v.partition(".")[2]) for v in (lo, step, hi)); b = int(bits)
        assert abs(float(lo) + st * (2 ** b - 2) - float(hi)) < .5 / 10 ** places + 1e-9, (t, name); BODY[t].append((b, name, unit, float(lo), st, places))
    said = int(re.search(rf"\({t}\)\*\*, (\d+) bits", text)[1]); assert 46 + sum(f[0] for f in BODY[t]) == said <= 90, t
def shifted(a, b): return max(sum(x == y + df for i, x in a.items() if (y := b.get(i + dt)) is not None) for dt in range(-99, 100) for df in range(-15, 16) if a != b or dt or df)
block = lambda n: {p + i: int(v) for p, l in zip((0, 46, 92), table(n)) for i, v in enumerate(l.split())}
assert shifted(block("short sync"), block("sync")) == 4 and shifted(block("short sync"), block("short sync")) <= 4 and all(sorted(l.split(), key=int) == [str(2 * i) for i in range(8)] for l in table("short sync"))
fields = [(0, 1), (0, 1), (0, 4), (callsign("N4IP"), 28), (11, 4), (int((28.5 + 90) * 2**20 / 180), 20), (int((-81.2 + 180) * 2**21 / 360), 21), (3, 2), (5, 3), (near(12340 / 10), 12), (near(88 / 4), 7),
          (near((-1.5 + 8) / .5), 5), (-41 + 90, 7), (near((3.72 - 2) / .025), 7), (near(4.8 / .1), 6)]
bits = "".join(f"{v:0{b}b}" for v, b in fields); assert len(bits) == 128
payload = int(bits, 2).to_bytes(16, "big"); want = table("example")
assert payload.hex() == want[0], (payload.hex(), want[0]); assert tones(payload) == want[1]

# Payloads in words, read with the text of section 6 only
KIND = [n for t, n, _ in re.findall(r"^\| ([0-9, ]+) \| ([a-z ]+) \| (.*) \|$", text.split("| Type | Name | For |")[1].split("\n\n")[0], re.M) for _ in t.split(",")]; assert len(KIND) == 16
Q = {int(k): (n, u, lo, st) for k, n, u, lo, st in re.findall(r"^\| (\d+) \| ([a-z0-9 ]+) \| ([^|]*?) ?\| ([-0-9.]+) \| ([0-9.]+) \| [-0-9.]+ \|$", text.split("<!-- table: quantities -->")[1], re.M)}
Q.update({56 + i: (f"number {c}", "", "0", "1") for i, c in enumerate("abcdefgh")}); assert len(Q) == 42
A38 = " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ/"
def words(p):
    b = f"{int(p, 16):0128b}"; at = [0]
    def take(n): v = int(b[at[0]:at[0] + n], 2); at[0] += n; return v
    take(2); kind, call, node = take(4), take(28), take(4); o = KIND[kind] if KIND[kind] != "free" else "other"
    chars = lambda n: "".join(chr(32 + take(6)) for _ in range(n)).rstrip()
    def name(call):
        if call >= 262177560: assert call < 266371864; return f"?{call - 262177560:06X}"
        v, c = call, ""
        for k in (27, 27, 27): c = (" ABCDEFGHIJKLMNOPQRSTUVWXYZ"[v % k]) + c; v //= k
        c = str(v % 10) + c; v //= 10; c = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[v % 36] + c; return (" 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[v // 36] + c).strip()
    who = name(call)
    if kind in BODY or kind in (12, 13):
        la, lo, gps, _ = (take(n) for n in (20, 21, 2, 3))
        o += f" {(la + .5) * 180 / 2**20 - 90:.4f},{(lo + .5) * 360 / 2**21 - 180:.4f}" if gps else " no position"
        for bits, n, unit, low, step, places in BODY.get(kind, []):
            v = take(bits); names = LISTS.get(n) or LISTS.get(f"{n}, {KIND[kind]}")
            if v == 2 ** bits - 1: continue
            if names: v = names[v] if v < len(names) else f"number {v}"; o += f", {v}" if n == "what" else f", {n} {v}"
            else: o += f", {n} {low + v * step:{'+' if n == 'climb' else ''}.{places}f} {unit}"
        if kind in BODY: assert int("0" + b[at[0]:]) == 0
    elif kind == 3: o += " " + chars(15)
    elif kind == 4:
        o += f" page {take(5)}"
        for i in range(1, 6):
            q, v = take(6), take(11)
            if q: n, u, lo, st = Q[q]; o += f"; {i} {n} {float(lo) + v * float(st):.{len(st.partition('.')[2])}f}" + (" " + u if u else "")
            else: assert v == 0
    elif kind == 6:
        v, what, rest = take(63), take(4), take(23); c = ""; assert rest == 0
        for _ in range(12): c = A38[v % 38] + c; v //= 38
        c = c.strip(); assert call == (262177560 + (crc(c.encode()) & 0x3FFFFF) if call >= 262177560 else callsign(c)); o += f" {c}, {KIND[what]}"
    elif kind == 7: o += f" format {take(10)}: {take(80):020x}"
    elif kind == 9:
        to, n, number = take(28), take(4), take(4); o += f" {number} to " + (f"{name(to)}-{n}" if to else "all") + ": " + chars(9)
    elif kind == 10: part, last, number = take(3), take(3), take(4); o += f" {number}, part {part + 1} of {last + 1}: " + chars(13); assert part <= last and take(2) == 0
    else: o += f" {take(90):023x}"
    return f"{who}-{node} {o}"
m = 0; seen = set()
for l in open(root + "/vectors/packets.txt"):
    if l[0] != "#": p, want = l.rstrip("\n").split(" ", 1); assert words(p) == want, (words(p), want); m += 1; seen.add(int(p, 16) >> 122 & 15)
assert seen == set(range(16)) - {5, 14} and m > 70
print(f"SPEC.md is right: {m} payloads in words, {n} test vectors, the worked example, the CRC and all parity checks agree")
