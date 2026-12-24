"""Writes vectors/packets.txt: packed by the C program, put in words by the receiver, and then checked against SPEC.md by check_spec.py.
usage: export_packets.py RECEIVER"""
import os, re, subprocess, sys
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
names = re.search(r"NAMES\[\] = \{(.*?)\};", open(root + "/c/astr_tx.c").read(), re.S)[1].replace('"', "").replace("\n", "").replace(" ", "").split(",")[1:]
table = {n: (float(lo), float(step)) for _, n, _, lo, step in (r for r in re.findall(r"^\| (\d+) \| ([a-z0-9 ]+) \| ([^|]*) \| ([-0-9.]+) \| ([0-9.]+) \|", open(root + "/SPEC.md").read(), re.M))}
cases = ["-c N4IP-11 -p 28.5,-81.2 -a 12340 -s 88 -v -1.5 -t -41 -b 3.72 -l 4.8 -g 5", "-c N4IP", "-c PJ4/N4IP-4 -p 12.2,-69 -a 9000 -b 4.1", "-c PJ4/N4IP-4 -N 1", "-c GB100ABC -T beacon -N 1", "-c VP8/G4WJS/MM -T buoy -N 1", "-c N4IP-15 -T moving -N 1", "-c N4IP-14 -T aircraft -N 1"]
high, low = "-p -89.99,179.99 -g 7 -a 99999 -s 9999 -v 99 -t 90 -b 9 -l 9 -w 99 -W 99 -d 99 -C 359", "-p 90,-180 -a -50 -s 0 -v -99 -t -120 -b 0 -l 0 -w 0 -W 0 -d -99 -C 0"
for kind, usual in dict(balloon="-a 11000 -t -52", buoy="-t 18.35 -w 1.2 -W 7 -s 0.8 -C 135 -b 3.9", beacon="-a 1545 -i mountain -d 20 -A dipole -t -4 -b 3.65", moving="-a 35 -s 96 -C 271 -i car -b 4.1", aircraft="-a 10670 -s 905 -C 82 -v 7.5 -i airplane -b 3.8").items():
    cases += [f"-c W1AW-2 -T {kind} -p 41.7148,-72.7273 {usual}", f"-c W1AW-3 -T {kind}", f"-c 9A1A -T {kind} {high}", f"-c ZZ9ZZZ -T {kind} {low}"]
for kind, field, count in ("beacon", "-i", 9), ("beacon", "-A", 7), ("moving", "-i", 10), ("aircraft", "-i", 8): cases += [f"-c AA0AAA-3 -T {kind} {field} {i}" for i in range(count)]
cases += ["-c N4IP -m HELLO", ("-c", "N4IP", "-m", "\"A\\B\" 1+2=3?_"), "-c GB100ABC-2 -m 73", "-c N4IP -F 1023 -X 20180960c0000000000f", "-c N4IP -X 00000000000000000000", "-c N4IP -q voltage=12.34,-,voltage=5,temperature=-5.1 -P 31",
          "-c N4IP -q number_a=0,number_b=1,number_c=2,number_d=3,number_e=2047", "-c N4IP -q number_f=5,number_g=9999,number_h=7",
          "-c N4IP -m HELLO -M ALL", "-c N4IP -m 123456789 -M K1JT-15 -k 15", "-c N4IP -m QSL -M PJ4/N4IP-4 -k 1", ("-c", "N4IP", "-L", "SHORT", "-K", "1")]
cases += [("-c", "N4IP-1", "-k", "5", "-L", "THIS TEXT DOES NOT FIT IN ONE PACKET, SO IT GOES OUT IN PARTS", "-K", str(k)) for k in range(1, 6)]
cases += ["-x " + f"{t << 122 | 0x001198b3c0 << 88 | 0xA8764321 << 58 | 3 << 47 | 0x123456789:032x}" for t in (12, 13, 15)]      # types that do not exist yet
for n in names:
    lo, step = table[n.replace("_", " ")]; cases.append(f"-c W1AW-1 -q {n}={lo - 5 * step:.3f},{n}={lo + step:.3f},{n}={lo + 1000 * step:.3f},{n}={lo + 2047 * step:.3f},{n}={lo + 3000 * step:.3f}")
with open(root + "/vectors/packets.txt", "w") as f:
    f.write("# payload (16 bytes, hex)  what it says, as astr-rx --explain prints it\n")
    for c in cases:
        p = subprocess.run([root + "/c/astr-tx", *(c.split() if isinstance(c, str) else c)], capture_output=True, text=True, check=True).stdout.split()[0]
        f.write(p + " " + subprocess.run([sys.argv[1], "--explain", p], capture_output=True, text=True, check=True).stdout)
print(len(cases), "packets")
