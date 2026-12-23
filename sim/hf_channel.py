"""HF test channel on real 8 kHz audio (numpy).

Copied from Mondrian (mondrian/modem.py, MIT, same author): Watterson two-path
fading, tuning offset and noise. Used here to test both classic SSTV and
Rembrandt through the same channel.
"""
import numpy as np

FS = 8000

# Named conditions: (Doppler spread Hz, second path delay ms). The three fading
# ones follow the usual CCIR good / moderate / poor figures.
CONDITIONS = {
    "awgn": (0.0, 0.0),
    "good": (0.1, 0.5),
    "moderate": (0.5, 1.0),
    "poor": (1.0, 2.0),
}


def analytic(y):
    """Real audio -> complex signal with only the positive frequencies."""
    n = len(y)
    Y = np.fft.fft(y)
    h = np.zeros(n)
    h[0] = 1
    h[1:(n + 1) // 2] = 2
    if n % 2 == 0:
        h[n // 2] = 1
    return np.fft.ifft(Y * h)


def hf_channel(x, snr3k_db, doppler_hz=0.0, delay_ms=0.0, fo_hz=0.0, seed=0, two_path=None, psig=None):
    """x: complex envelope or real audio at 8 kHz. Watterson model: two
    equal-power paths `delay_ms` apart, each with Gaussian Doppler spread
    `doppler_hz` (two sigma). doppler_hz = 0 gives a static channel (one
    path unless two_path=True). Noise is set against the mean signal power
    (or `psig` if given, e.g. the power while the signal is on):
    snr3k_db is S/N in a 3 kHz bandwidth. Returns real audio."""
    rng = np.random.default_rng(seed)
    xa = analytic(np.real(x)) if np.isrealobj(x) else np.asarray(x)
    n = len(xa)
    if psig is None:
        psig = np.mean(np.real(xa) ** 2)
    d = int(round(delay_ms * 1e-3 * FS))

    def gain():
        if doppler_hz <= 0:
            return np.ones(n)
        m = n // 80 + 8                                   # 100 Hz gain rate
        f = np.fft.fftfreq(4 * m, d=80 / FS)
        w = np.exp(-f ** 2 / (2 * (doppler_hz / 2) ** 2))
        z = (rng.standard_normal(4 * m) + 1j * rng.standard_normal(4 * m)) * np.sqrt(0.5)
        g = np.fft.ifft(z * np.sqrt(w)) * 4 * m / np.sqrt(w.sum())
        t = np.arange(n) / 80.0
        return np.interp(t, np.arange(m), g[:m].real) + 1j * np.interp(t, np.arange(m), g[:m].imag)

    if doppler_hz > 0 or two_path:
        y = gain() * xa * np.sqrt(0.5)
        y[d:] += (gain() * xa)[:n - d] * np.sqrt(0.5)
    else:
        y = xa.copy()
    y = y * np.exp(2j * np.pi * (fo_hz * np.arange(n) / FS + rng.random()))
    pn = psig / 10 ** (snr3k_db / 10) * (FS / 2) / 3000.0
    return np.real(y) + rng.standard_normal(n) * np.sqrt(pn)
