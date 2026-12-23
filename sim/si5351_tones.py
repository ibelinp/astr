"""Can an Si5351 (25 MHz ref, integer output divider, fractional PLL a+b/c, c<=1048575) make exact tone steps?"""
for f in (7.04e6, 10.14e6, 14.097e6, 21.095e6, 28.125e6):
    div = int(900e6 // f) & ~1
    for sp in (5., 2.5, 1.25):
        n = max(n for n in range(1, 500) if round(25e6 * n / (div * sp)) <= 1048575)
        c = round(25e6 * n / (div * sp)); base = round((f * div / 25e6 % 1) * c)
        got = 25e6 / c / div * n
        print(f"{f/1e6:7.3f} MHz div {div:3} spacing {sp:4}: c={c:7} b-step={n:2} -> {got:.6f} Hz, top-tone error {15*(got-sp)*1e3:.3f} mHz, base grid {sp/n:.2f} Hz")
