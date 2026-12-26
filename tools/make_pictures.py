"""Draws docs/banner.png, docs/icon.png, docs/signal.png and docs/weak.png. Needs matplotlib, Google Chrome and the built programs.
usage: make_pictures.py RECEIVER [CHROME [banner] [icon] [signal] [weak]]      The packet in the pictures is real, and so is the decode in weak.png.
tools/land.txt is land and sea every 2 degrees, made from Natural Earth outlines (public domain)."""
import json, math, os, re, subprocess, sys, tempfile, wave
import numpy as np
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
RX = sys.argv[1]; CHROME = sys.argv[2] if len(sys.argv) > 2 else "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
NIGHT, SEA, CORAL, SAND, AQUA, PAPER = "#07112a", "#1c7796", "#ff6a45", "#e6d9b8", "#5fd0d6", "#fbf7ec"
payload, tones = re.search(r"<!-- table: example -->\n```\n(\w+)\n(\w+)", open("SPEC.md").read()).groups()      # N4IP-11
tone = [int(c, 16) for c in tones]; sync = lambda i: i < 8 or 46 <= i < 54 or i >= 92

def render(name, w, h, body, scale=2):
    with tempfile.TemporaryDirectory() as d:
        page = os.path.join(d, "p.html")
        open(page, "w").write(f'<!DOCTYPE html><meta charset="utf-8"><style>html,body{{margin:0;background:transparent}}svg{{display:block}}</style><svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>')
        subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--hide-scrollbars", f"--user-data-dir={d}/profile", f"--force-device-scale-factor={scale}", "--default-background-color=00000000",
                        f"--window-size={w},{h}", f"--screenshot={os.path.abspath(name)}", "file://" + page], check=True, capture_output=True, timeout=60)
    from PIL import Image; Image.open(name).save(name, optimize=True)

GLOW, AMBER, DARK, INK = "#46d9e6", "#ffb347", "#050a14", "#eef4fa"

# Fine line symbols, 48 units high, foot at 0, 0
SYMBOL = {"balloon": '<path d="M0-13C-17-23-18-48 0-48S17-23 0-13ZM0-48c-8 7-8 26 0 35 8-9 8-28 0-35M0-13V-5M-4-5h8v6h-8z"/>',
          "buoy": '<path d="M-14-8h28l-5 9H-9zM-7-8l4-23h6l4 23M-5-19H5M0-31v-6"/><circle cx="0" cy="-40" r="3"/>',
          "beacon": '<path d="M-9 1 0-34 9 1M-6-11H6M-4-20H4M-9 1 6-11-4-20M9 1-6-11 4-20M8-46a10 10 0 0 1 0 15M-8-46a10 10 0 0 0 0 15"/><circle cx="0" cy="-38.500" r="2.500"/>'.replace(".500", ".5")}
def symbol(name, x, y, k, color=INK, width=1.6):
    return f'<g transform="translate({x:.1f} {y:.1f}) scale({k})" fill="{DARK}" fill-opacity=".55" stroke="{color}" stroke-width="{width/k:.2f}" stroke-linejoin="round" stroke-linecap="round">{SYMBOL[name]}</g>'

def waterfall(w, h, seconds, low, high, snr):
    """The packet of the pictures in real computed noise, as a PNG inside a data address. Time runs to the right."""
    import base64, io; from PIL import Image
    FS = 4000; rng = np.random.default_rng(5); n = int(FS * (seconds + 1)); x = np.zeros(n); at = int((seconds - 20) / 2 * FS)
    ph = 2 * np.pi * np.cumsum(1500 + 5.0 * np.repeat(tone, FS // 5)) / FS; x[at:at + len(ph)] = np.sin(ph)
    x += rng.standard_normal(n) * np.sqrt(0.5 / 10**(snr / 10) * (FS / 2) / 2500)
    N = FS // 5; win = np.hanning(N); fr = np.fft.rfftfreq(N * 8, 1 / FS); sel = (fr >= low) & (fr <= high); col = []
    for i in np.linspace(0, seconds * FS, w).astype(int): col.append(np.abs(np.fft.rfft(x[i:i + N] * win, N * 8))[sel] ** 2)
    d = 10 * np.log10(np.array(col).T[::-1] / np.median(col)); v = np.clip((d + 5) / 38, 0, 1)
    stops = np.array([0, .3, .55, .8, 1]); rgb = np.array([[5, 10, 20], [8, 34, 58], [16, 104, 138], [70, 217, 230], [240, 255, 255]])
    im = Image.fromarray(np.stack([np.interp(v, stops, rgb[:, c]) for c in range(3)], -1).astype("uint8")).resize((w, h), Image.BICUBIC); b = io.BytesIO(); im.save(b, "PNG")
    return "data:image/png;base64," + base64.b64encode(b.getvalue()).decode()

def globe(cx, cy, R, lat0, lon0):
    """Dotted land on a globe seen from above lat0, lon0. Returns the drawing and a function from latitude, longitude and height to the page."""
    a, o = math.radians(lat0), math.radians(lon0)
    def at(lat, lon, up=1.0):
        p, l = math.radians(lat), math.radians(lon) - o
        x, y, z = math.cos(p) * math.sin(l), math.cos(a) * math.sin(p) - math.sin(a) * math.cos(p) * math.cos(l), math.sin(a) * math.sin(p) + math.cos(a) * math.cos(p) * math.cos(l)
        return cx + R * up * x, cy - R * up * y, z
    def path(pts):
        d, pen = "", False
        for x, y, z in pts:
            if z < 0: pen = False; continue
            d += f"{'L' if pen else 'M'}{x:.1f} {y:.1f}"; pen = True
        return d
    grid = "".join(path([at(q, l) for q in range(-90, 91, 3)]) for l in range(-180, 180, 20)) + "".join(path([at(q, l) for l in range(-180, 181, 3)]) for q in range(-60, 81, 20))
    dots = ""
    for i, line in enumerate(open("tools/land.txt")):           # rows from 89 north, every 2 degrees; each digit is 4 dots
        lat = 89 - 2 * i; bits = "".join(f"{int(c, 16):04b}" for c in line.strip()); every = max(1, round(1 / max(.05, math.cos(math.radians(lat)))))
        for m, b in enumerate(bits):
            if b == "0" or m % every: continue
            x, y, z = at(lat, -179 + 2 * m)
            if z > .04: dots += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{.7 + 1.5 * z:.2f}" opacity="{.25 + .7 * z:.2f}"/>'
    return f'''<circle cx="{cx}" cy="{cy}" r="{R * 1.22}" fill="url(#air)"/><circle cx="{cx}" cy="{cy}" r="{R}" fill="url(#ball)" stroke="{GLOW}" stroke-opacity=".55" stroke-width="1.2"/>
      <path d="{grid}" fill="none" stroke="#7fb6d6" stroke-opacity=".13" stroke-width="1"/><g fill="#5f9dc4">{dots}</g>''', at

def hop(at, a, b, color, lift):
    """A signal path along the great circle, raised above the ground."""
    u, v = (np.array([math.cos(math.radians(p)) * math.cos(math.radians(l)), math.cos(math.radians(p)) * math.sin(math.radians(l)), math.sin(math.radians(p))]) for p, l in (a, b))
    w = math.acos(float(u @ v)); d = ""
    for i in range(61):
        t = i / 60; q = (math.sin((1 - t) * w) * u + math.sin(t * w) * v) / math.sin(w); x, y, _ = at(math.degrees(math.asin(q[2])), math.degrees(math.atan2(q[1], q[0])), 1 + lift * 4 * t * (1 - t)); d += f"{'L' if i else 'M'}{x:.1f} {y:.1f}"
    x, y, _ = at(*b)
    return f'<path d="{d}" fill="none" stroke="{color}" stroke-width="6" stroke-opacity=".14"/><path d="{d}" fill="none" stroke="{color}" stroke-width="1.7"/><circle cx="{x:.1f}" cy="{y:.1f}" r="7" fill="{color}" fill-opacity=".2"/><circle cx="{x:.1f}" cy="{y:.1f}" r="3" fill="{INK}"/>'

DEFS = f'''<defs><radialGradient id="ball" cx=".38" cy=".3" r=".85"><stop offset="0" stop-color="#12304e"/><stop offset=".65" stop-color="#091a30"/><stop offset="1" stop-color="{DARK}"/></radialGradient>
  <radialGradient id="air"><stop offset=".78" stop-color="{GLOW}" stop-opacity=".3"/><stop offset="1" stop-color="{GLOW}" stop-opacity="0"/></radialGradient>
  <linearGradient id="fade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#000"/><stop offset=".22" stop-color="#fff"/></linearGradient><mask id="soft" maskContentUnits="objectBoundingBox"><rect width="1" height="1" fill="url(#fade)"/></mask></defs>'''

def banner():
    W, H, T = 1280, 420, 142; ball, at = globe(990, 216, 194, 31, -50); font = 'font-family="Helvetica Neue, Inter, Arial, sans-serif"'
    air, sea, peak = (42, -44), (16, -48), (64, -21); hops = ""
    for a, c, to in ((air, GLOW, ((40.5, -74), (51.5, -1), (28.5, -81), (40, -4))), (sea, AMBER, ((28.5, -81), (15, -17))), (peak, "#b9a3ff", ((60, 25), (45.5, -75)))):
        hops += "".join(hop(at, a, b, c, .13) for b in to)
    marks = ""
    for name, a, c in (("balloon", air, GLOW), ("buoy", sea, AMBER), ("beacon", peak, "#b9a3ff")):
        x, y, _ = at(*a); marks += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="4" fill="{c}"/>' + symbol(name, x, y - 5, 1.15 if name == "balloon" else .95, INK, 1.9)
    render("docs/banner.png", W, H, f'''{DEFS}<rect width="{W}" height="{H}" fill="{DARK}"/>{ball}{hops}{marks}
      <image href="{waterfall(1280, T, 21.5, 1484, 1606, 4)}" x="0" y="{H-T}" width="{W}" height="{T}" preserveAspectRatio="none" mask="url(#soft)"/>
      <text x="60" y="154" {font} font-weight="500" font-size="118" letter-spacing="-1.5" fill="{INK}"><tspan fill="{GLOW}">ASTR</tspan>a</text>
      <text x="66" y="203" {font} font-weight="400" font-size="27" fill="{INK}">Weak-signal telemetry on shortwave</text>
      <text x="66" y="240" {font} font-weight="400" font-size="21" fill="{GLOW}">128 bits, 80 Hz, 20 seconds, any time</text>''')

def icon():
    ball, at = globe(256, 640, 300, 24, -50); w, x0, y0, k = 38, 104, 318, 13.5
    y = [y0 - t * k for t in tone[:8]]; bar = lambda g, o: "".join(f'<rect x="{x0+i*w-g:.1f}" y="{v-g:.1f}" width="{w+2*g}" height="{15+2*g}" rx="{2+g}" fill="{GLOW}" fill-opacity="{o}"/>' for i, v in enumerate(y))
    steps = "".join(f'M{x0+i*w+w} {y[i]+7.5:.1f}V{y[i+1]+7.5:.1f}' for i in range(7))
    render("docs/icon.png", 512, 512, f'{DEFS}<clipPath id="r"><circle cx="256" cy="256" r="246"/></clipPath><circle cx="256" cy="256" r="246" fill="{DARK}"/><g clip-path="url(#r)">{ball}</g><path d="{steps}" stroke="{GLOW}" stroke-opacity=".5" stroke-width="3"/>{bar(7, .16)}{bar(0, 1)}<circle cx="256" cy="256" r="245" fill="none" stroke="{GLOW}" stroke-opacity=".8" stroke-width="4"/>', 2)

def signal():
    import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt; plt.rcParams["font.family"] = ["Helvetica Neue", "Arial", "sans-serif"]
    fig, a = plt.subplots(figsize=(12.8, 4.2), dpi=200, facecolor=DARK); a.set_facecolor(DARK)
    for i in (0, 46, 92): a.axvspan(i * .2, (i + 8) * .2, color=AMBER, alpha=.1, lw=0); a.text((i + 4) * .2, 84, "sync", color=AMBER, ha="center", fontsize=14)
    for i in (8, 54): a.text((i + 19) * .2, 84, "data", color=GLOW, ha="center", fontsize=14)
    a.bar([i * .2 for i in range(100)], 4, .2, [t * 5 + .5 for t in tone], align="edge", color=[AMBER if sync(i) else GLOW for i in range(100)], lw=0)
    a.set_xlim(0, 20); a.set_ylim(-1, 82); a.set_xticks(range(0, 21, 5)); a.set_yticks(range(0, 81, 20)); a.grid(color="#7fb6d6", alpha=.13); a.set_axisbelow(True)
    a.set_xlabel("seconds", color=INK, fontsize=13); a.set_ylabel("Hz above the lowest tone", color=INK, fontsize=13); a.tick_params(colors=INK, labelsize=12, length=0); [v.set_visible(False) for v in a.spines.values()]
    fig.subplots_adjust(left=.065, right=.985, top=.9, bottom=.155); fig.savefig("docs/signal.png", facecolor=DARK)

def weak():
    import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt; from matplotlib.colors import LinearSegmentedColormap
    FS, F0, LEAD = 12000, 1500.0, 4; rng = np.random.default_rng(11); n = FS * 28; x = np.zeros(n)
    ph = 2 * np.pi * np.cumsum(F0 + 5.0 * np.repeat(tone, FS // 5)) / FS; x[LEAD * FS:LEAD * FS + len(ph)] = np.sin(ph)
    noise = lambda snr: rng.standard_normal(n) * np.sqrt(0.5 / 10**(snr / 10) * (FS / 2) / 2500)
    cmap = LinearSegmentedColormap.from_list("f", [NIGHT, "#12315a", SEA, AQUA, PAPER]); plt.rcParams["font.family"] = ["Futura", "sans-serif"]
    fig, ax = plt.subplots(1, 2, figsize=(12.8, 4.3), dpi=200, facecolor=PAPER); said = None
    for a, snr, title in zip(ax, (0, -21), ("A strong signal", "The same packet at \u221221 dB")):
        y = x + noise(snr); step = FS // 20; win = np.hanning(FS // 5); fr = np.fft.rfftfreq(FS // 5 * 4, 1 / FS); sel = (fr > 1440) & (fr < 1640)
        s = np.array([np.abs(np.fft.rfft(y[i:i + FS // 5] * win, FS // 5 * 4))[sel] ** 2 for i in range(0, n - FS // 5, step)]).T; m = np.median(s) / math.log(2); d = 10 * np.log10(s / m)
        a.imshow(d, origin="lower", aspect="auto", extent=(0, n / FS - 0.2, 1440, 1640), cmap=cmap, vmin=-6, vmax=14 if snr < 0 else 24, interpolation="bilinear")
        a.set_title(title, loc="left", fontsize=17, color=NIGHT, pad=9); a.set_xlabel("seconds", color=NIGHT, fontsize=11); a.tick_params(colors=NIGHT, labelsize=10); [v.set_visible(False) for v in a.spines.values()]
        if snr < 0:
            with tempfile.TemporaryDirectory() as t:
                fn = os.path.join(t, "w.wav")
                with wave.open(fn, "wb") as w: w.setnchannels(1); w.setsampwidth(2); w.setframerate(FS); w.writeframes((y / abs(y).max() * 30000).astype("<i2").tobytes())
                o = [json.loads(l) for l in subprocess.run([RX, "--json", fn], capture_output=True, text=True, check=True).stdout.splitlines()]
            assert [r["payload"] for r in o] == [payload], o; r = o[0]
            said = f"Decoded from the audio on the right:   {r['callsign']}-{r['node']}    {r['lat']:.2f}, {r['lon']:.2f}    {r['altitude_m']} m    {r['speed_kmh']} km/h    {r['temperature_c']} °C    {r['battery_v']:.2f} V".replace("-81", "\u221281").replace("    -", "    \u2212")
    ax[0].set_ylabel("audio frequency, Hz", color=NIGHT, fontsize=11); fig.subplots_adjust(left=0.058, right=0.988, top=0.9, bottom=0.235, wspace=0.09)
    fig.text(0.058, 0.055, said, fontsize=14.5, color="#c23a16"); fig.savefig("docs/weak.png", facecolor=PAPER); print(said)
    from PIL import Image; Image.open("docs/weak.png").convert("RGB").quantize(128, dither=Image.Dither.NONE).save("docs/weak.png", optimize=True)

only = sys.argv[3:]                                     # names of the pictures to draw; all if none are given
for f in (banner, icon, signal, weak):
    if not only or f.__name__ in only: f()
