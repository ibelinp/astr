"""Writes vectors/packets.txt: packed by the C program, put in words by the receiver, and then checked against SPEC.md by check_spec.py.
usage: export_packets.py RECEIVER"""
import os, re, subprocess, sys
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
names = re.search(r"NAMES\[\] = \{(.*?)\};", open(root + "/c/astr_tx.c").read(), re.S)[1].replace('"', "").replace("\n", "").replace(" ", "").split(",")[1:]
table = {n: (float(lo), float(step)) for _, n, _, lo, step in (r for r in re.findall(r"^\| (\d+) \| ([a-z0-9 ]+) \| ([^|]*) \| ([-0-9.]+) \| ([0-9.]+) \|", open(root + "/SPEC.md").read(), re.M))}
cases = ["-c N4IP-11 -p 28.5,-81.2 -a 12340 -s 88 -v -1.5 -t -41 -b 3.72 -l 4.8 -g 5", "-c PJ4/N4IP-4 -p 12.2,-69 -a 9000 -b 4.1", "-c PJ4/N4IP-4 -N 1", "-c GB100ABC -T 2 -N 1", "-c VP8/G4WJS/MM -T 1 -N 1", "-c N4IP-15 -T 1 -N 1",
         "-c 9A1A -T 1 -p -89.99,179.99 -a 99999 -s 999 -v 99 -t 60 -b 9 -l 9", "-c ZZ9ZZZ -T 2 -p 90,-180 -a -50 -v -99 -t -120 -b 0", "-c AA0AAA-3 -t 5",
         "-c N4IP -m HELLO", ("-c", "N4IP", "-m", "\"A\\B\" 1+2=3?_"), "-c GB100ABC-2 -m 73", "-c N4IP -X 2f0123456789abcdef01234", "-c N4IP -q voltage=12.34,-,voltage=5,temperature=-5.1 -P 31",
         "-c N4IP -q number_a=0,number_b=1,number_c=2,number_d=3,number_e=2047", "-c N4IP -q number_f=5,number_g=9999,number_h=7"]
for n in names:
    lo, step = table[n.replace("_", " ")]; cases.append(f"-c W1AW-1 -q {n}={lo - 5 * step:.3f},{n}={lo + step:.3f},{n}={lo + 1000 * step:.3f},{n}={lo + 2047 * step:.3f},{n}={lo + 3000 * step:.3f}")
with open(root + "/vectors/packets.txt", "w") as f:
    f.write("# payload (16 bytes, hex)  what it says, as astr-rx --explain prints it\n")
    for c in cases:
        p = subprocess.run([root + "/c/astr-tx", *(c.split() if isinstance(c, str) else c)], capture_output=True, text=True, check=True).stdout.split()[0]
        f.write(p + " " + subprocess.run([sys.argv[1], "--explain", p], capture_output=True, text=True, check=True).stdout)
print(len(cases), "packets")
