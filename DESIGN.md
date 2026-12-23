# ASTR waveform: study and proposal

Draft 4, 2026-12-22. To build a modem, read [SPEC.md](SPEC.md) instead: where they differ, the specification is right.
Everything here is simulation. The first test on the air is described in MODEM.md.
The working modem, how to use it and its own measurements are in [MODEM.md](MODEM.md). It now hears 1 to 2 dB weaker signals than the receiver simulated here.
SNR is in 2500 Hz throughout. "50%" and "90%" are the share of packets decoded.

## Proposal

One waveform at one speed, sent as many times as the link needs.

| | Draft spec | Proposed | Why |
|---|---|---|---|
| Tones, rate | 16-FSK, 5 baud, 80 Hz | same | about 1 dB better than FST4-style 4-FSK for the same energy |
| Error correction | binary LDPC(256,128) | GF(256) LDPC (38,19), one code symbol per pair of tones | about 2 dB better together with 2-symbol detection, same transmitter |
| Detection | one symbol at a time | one and two symbols, keep what passes the CRC | the pair code loses nothing in between |
| Sync | 8 symbols at the start | 3 blocks of 8: start, middle, end | one block can vanish in a fade |
| Whitening | none | payload mixed with a fixed pattern | packets full of zeros lost about 1 dB to long single tones; found while testing the modem |
| Check | CRC-16 or 24, no room for it in (256,128) | CRC-24 | an always-on receiver tries very many candidates |
| More range | slower modes | repeat the burst 2, 4 or 8 times, receiver adds the copies | better in fading, tolerates drift, one search for the receiver |
| Neural network | optional | none | |
| Start time | any | any | |

One burst is 100 tones, 20.0 s: 24 sync and 76 data. The data is 128 bits plus CRC-24, exactly 19 code
symbols. A strong signal decodes from the first burst, a weak one after two or four. The node
needs no other mode.

## Performance

Blind reception: random start time, frequency and drift, receiver told nothing.
160 packets per point; allow about 0.3 dB of uncertainty, more in fading.

| Sent | Time | Plain noise 50% / 90% | Moderate fading 50% / 90% | Poor fading 50% / 90% |
|---|---|---|---|---|
| **Full packet, 128 bits** | | | | |
| 1 burst | 20 s | -22.3 / -21.6 | -19.9 / -17.1 | -19.1 / -16.8 |
| 4 repeats | 80 s | -26.7 / -26.0 | -26.2 / -24.8 | -25.4 / -24.3 |
| **Short packet, 64 bits** | | | | |
| 1 burst | 20 s | -24.1 / -23.3 | -22.6 / -20.3 | -22.2 / -20.2 |
| 4 repeats | 80 s | -28.3 / -27.2 | -27.8 / -26.6 | -27.3 / -26.1 |

Energy per payload bit over noise density in plain noise, 50%, one transmission, sync included:
ASTR 3.6 dB, FST4-60 4.2 dB, FT8 5.4 dB, WSPR 6.4 dB. ASTR's longer message helps it here.
The others are from their published thresholds.

## Fine timing makes 2-symbol detection work

Two-symbol detection compares the phase of two different tones. A timing error of 1/16 symbol turns
the phase between tones 8 steps apart by half a cycle. With coarse timing the new code gained only
0.4 dB. The Costas blocks span nearly all the tones, so summing them in phase over 4 and 8 symbols
gives time to about 1/200 symbol; blind decoding at -21 dB then rose from 78% to 98%.
The transmitter should keep its phase continuous between tones. The stress tests show what it costs if not.

## Stress tests

The receiver gets raw samples at an unknown level and works out everything else itself. One burst, full packet.
Nothing found here calls for a different waveform. Two things must be in every receiver: a static
blanker and removal of steady carriers.

**Hardware and static.** Percent decoded, 100 packets per point:

| | Plain noise -22 dB | -21 | -20 | Moderate fading -18 | -16 |
|---|---|---|---|---|---|
| Nothing wrong | 71 | 99 | 100 | 82 | 100 |
| Phase jump about 20° at each tone change | 56 | 99 | 100 | 84 | 97 |
| Phase jump about 60° | 1 | 62 | 99 | 70 | 91 |
| Phase random at each tone change | 0 | 19 | 86 | 61 | 93 |
| Static crashes, 1 per second | 45 | 92 | 99 | 75 | 96 |
| Static crashes, 3 per second | 1 | 58 | 98 | 61 | 94 |
| The same without the blanker | 0 | 0 | 0 | 0 | 2 |
| Frequency bows by 0.5 Hz | 55 | 98 | 99 | 79 | 98 |
| Frequency bows by 1.5 Hz | 4 | 32 | 96 | 65 | 96 |
| Frequency steps by 0.5 Hz at a random moment | 53 | 95 | 100 | 79 | 96 |
| Frequency steps by 2 Hz at a random moment | 12 | 35 | 92 | 59 | 90 |

Crashes last 40 ms on average and are about 25 dB above the noise.

**Interference.** Real packets with a real CRC, 64 per point:

| | Plain noise -21 dB | Moderate fading -16 dB |
|---|---|---|
| Nothing else on the air | 98 | 100 |
| 2 steady carriers nearby, not removed | 22 | 48 |
| 2 steady carriers, removed | 98 | 100 |
| 5 steady carriers, removed | 98 | 100 |
| 5 other bursts on the air at once in 2.8 kHz | 81 (56 without subtraction) | 84 (66) |
| 15 other bursts | 70 (27) | 64 (27) |
| 30 other bursts | 61 (8) | 38 (17) |

The other bursts are up to 21 dB stronger than the wanted one. "Subtraction" means a decoded burst is
rebuilt, removed, and the receiver looks again. The carriers were perfectly steady; real ones wander.

**False packets.** None in 1280 interference trials. On noise alone, none of 48,000 decoder runs gave a valid
codeword, before the CRC was even checked. Together with CRC-24 that puts false packets on pure noise at
well under one a year for one receiver.

# How we got here

The results below used the first code, GF(16), with single-symbol detection. They led to the choice
of repeats and of the sync layout, and have not been repeated with the new code.

## Repeats against slow modes

One burst of about 15 s cannot carry 128 bits at -23 dB with a dependable margin.
At -24 dB it would leave 0.5 dB of energy per bit over noise density; FT8 runs at 5.4 dB.
Four repeats do reach the target, already with the first code.

Blind reception: random start time, frequency and drift, receiver told nothing.
120 packets per point, so thresholds are good to roughly 0.3 dB (more in fading).

| Sent | Time | Plain noise 50% / 90% | Moderate fading 50% / 90% | Poor fading 50% / 90% |
|---|---|---|---|---|
| 1 burst | 19 s | -21.0 / -20.2 | -18.7 / -15.8 | -18.2 / -16.0 |
| 2 repeats | 38 s | -23.1 / -22.2 | -21.9 / -19.9 | -21.8 / -19.9 |
| 4 repeats | 77 s | -25.2 / -24.2 | **-24.4 / -23.2** | **-24.2 / -23.2** |
| Half speed, once | 38 s | -23.9 / -23.1 | -21.4 / -19.2 | -20.8 / -18.8 |
| Quarter speed, once | 77 s | **-26.9 / -26.1** | -23.9 / -22.0 | -20.3 / not reached |

Slow modes win by up to 1.9 dB in plain noise. Repeats win in fading, and at quarter speed
fast fading breaks the signal. With drift up to 0.1 Hz/s the moderate-fading results
did not change by more than 0.5 dB.

Channels: moderate is 0.5 Hz Doppler spread and 1 ms delay; poor is 1 Hz and 2 ms.

## Sync is not the weak point

In every case above the receiver found at least 94% of the bursts, at levels where almost
none could be decoded. More sync symbols would not help; spreading them does. In moderate
fading, one block of 8 at the start needed -10 dB for 90%, three spread blocks -16.3 dB.

The search covers about 1/20 of a 2.8 kHz passband and tries 10 candidates there,
equivalent to roughly 480 candidates per burst over the full passband.

## Against FST4 and WSPR

FST4 is close to the theoretical limit on steady paths, and ASTR borrows two of its ideas: spread
sync blocks and multi-symbol detection. Its 4 tones are not the better choice here. Theoretical bounds
for the same 144 bits and energy, perfect sync, 90%:

| | Time | Plain noise | Slow fading | Moderate | Poor |
|---|---|---|---|---|---|
| 4 tones, 4-symbol detection (FST4 style) | 14.4 s | -21.4 | -16.2 | -17.7 | -16.7 |
| 16 tones, 2-symbol detection | 14.4 s | -22.3 | -16.7 | -18.8 | -17.7 |
| 4 tones, 4-symbol detection (FST4 style) | 57.6 s | -27.5 | -23.7 | not reached | not reached |
| 16 tones, single-symbol detection | 57.6 s | -27.3 | -23.6 | -23.8 | not reached |

The price of 16 tones is bandwidth: 80 Hz against about 40.

WSPR, same channels. WSPR is a theoretical bound with simple detection and perfect sync;
better detection gains 2 to 3 dB on steady paths, and none in moderate or poor fading.
WSPR's published figure is -31 dB. ASTR is the blind result with the new code.

| | Time | Data | Plain noise 50% | Moderate 90% | Poor 90% |
|---|---|---|---|---|---|
| WSPR | 111 s | 50 bits | -30.4 | -27.0 | not reached |
| ASTR short, 4 repeats | 80 s | 64 bits | -28.3 | -26.6 | -26.1 |
| ASTR full, 4 repeats | 80 s | 128 bits | -26.7 | -24.8 | -24.3 |

WSPR reaches further on quiet paths. In moderate fading they are level, and in poor fading ASTR
keeps working.

### The short packet

64 bits of payload and CRC-24 in the same burst: enough for a position, altitude and battery, with a
stronger code. About 2 dB better than the full packet. A receiver has to try both codes on each burst.

## The 128 bits: proposal for the balloon packet

| Field | Bits | |
|---|---|---|
| Direction | 1 | 0 down, 1 up |
| Listening after this group | 1 | receive window opens |
| Packet type | 4 | 0 balloon, 1 buoy, 2 beacon, 3 text, 4 sensor, 5 command, 6 name, 7 custom |
| Callsign | 28 | any standard callsign, or a code for a longer one |
| Node number | 4 | 16 transmitters per callsign |
| Latitude | 20 | 19 m steps |
| Longitude | 21 | 19 m steps at the equator, finer elsewhere |
| Altitude | 12 | 10 m steps to 40,950 m |
| Speed | 7 | 4 km/h steps to 508 km/h |
| Climb | 5 | 0.5 m/s steps, -8 to +7.5 m/s |
| Temperature | 7 | 1 °C steps, -90 to +37 °C |
| Battery | 7 | 25 mV steps, 2.0 to 5.175 V |
| Solar | 6 | 100 mV steps to 6.3 V |
| GPS quality | 2 | none, old, 2D, 3D |
| Group counter | 3 | same for every repeat in a group |
| **Total** | **128** | |

- **Repeats must be bit-for-bit identical,** or they cannot be added. A new GPS fix or counter
  goes into the next group. The receiver supplies the time.
- **Fields that rarely change come first.** The first 38 bits are the same for the whole flight, and
  the top bits of the position change slowly. A receiver that is tracking a balloon can use them.
- Direction of travel is left out: it follows from two positions.
- Every other packet type keeps the first 38 bits and is free to use the remaining 90.

### Longer callsigns

PJ4/N4IP needs up to 63 bits, and with a position there is no room for that. So such a node sends a 22-bit code in place of the callsign, and
its full callsign in a packet of its own now and then. FT8 does something similar. The database can put the name to
packets that came before it. The price is one extra packet about every 10 minutes, and a small chance that two callsigns share a code:
about 1 in 9 that any two do among 1000 such callsigns.

### Sensors

Traquito's extended telemetry for WSPR lets the owner define any fields, packed as tightly as possible. It is flexible, but the definition does not go over the air:
the receiving side must get it some other way, and old messages can only be read with the definition of their time.
ASTR spends 6 bits per reading to say what it is. Five readings fit instead of perhaps seven, and everyone can
read them, today and in ten years. For anything else there is the custom packet.

### Known bits

First code, one burst, perfect sync, gain when part of the packet is already known:

| Known | Plain noise 50% / 90% | Moderate 50% / 90% | Poor 50% / 90% |
|---|---|---|---|
| nothing | -21.0 / -20.5 | -18.7 / -16.5 | -18.5 / -16.5 |
| 36 bits: which balloon | -21.6 / -20.7 | -19.5 / -17.3 | -19.1 / -17.3 |
| 64 bits: also roughly where | -22.0 / -21.3 | -20.3 / -18.0 | -20.3 / -18.2 |

So 0.2 to 0.8 dB from the identity and 0.8 to 1.8 dB with the rough position. The receiver now does this, as a hint and not as a
fact, and every packet must still pass the CRC. MODEM.md has the results.

## How far the simulator can be trusted

- Its bounds for FST4-15, -30 and -60 are within 0.2 dB of the published thresholds.
- The first code's results were repeated on real 8 kHz audio through the separate HF channel
  simulator from Mondrian and Rembrandt: within 0.4 dB in all eight cases.
- In the performance table the decoder is given the average signal level. The stress-test receiver estimates
  it and decodes just as well.
- The interference tests above use a 320 Hz slice of the band. The modem was later tested on the full band, see MODEM.md.
- That test showed that the receiver must never treat a single tone as near-certain evidence: it may belong to another
  burst. Before this limit, about half of the strong bursts were lost when 15 shared a fading band; now nearly all decode.
- Not modeled: voice or data signals from other modes, a real radio's filters and AGC, real recordings.
- Repeats were sent back to back. On very slowly fading paths (0.1 Hz) they need gaps between
  them to help fully. That was only tested with perfect sync.

## Transmitter

By calculation, an Si5351 with a 25 MHz reference makes the 5 Hz steps to within 0.00002 Hz on
40, 30, 20, 15 and 10 m, by choosing the PLL denominator per band. Phase continuity between
tones needs a bench test: random phase would cost about 1.3 dB in plain noise. The Si5338 has
not been checked.

## Still to do

1. A better GF(256) code. Four simple constructions were tried; they were equal within the noise.
2. Decoder cost. The GF(256) decoder needs far more work than GF(16): fine on a computer, to be measured
   on a balloon's microcontroller.
3. Follow a frequency that curves during the burst: a 1.5 Hz bow costs about 1 dB now.
4. Repeat timing: how a receiver knows which bursts belong together, and the gaps between them.
5. Combining soft data from several ground stations. Untested; the arithmetic is that of repeats.
6. A layout for the 64-bit packet.
7. VHF and UHF: drift and Doppler grow with frequency, so a faster version is likely needed.

## Files

| | |
|---|---|
| `sim/astr_sim.py` | channels, codes, bounds |
| `sim/blind_sync.py` | blind receiver chain |
| `sim/run_sync.py`, `run_repeats.py`, `run_study.py`, `run_wspr.py` | the experiments |
| `sim/nn_ceiling.py`, `si5351_tones.py`, `check.py` | detection ceiling, tone steps, sanity checks |
| `sim/nbcode.py`, `run_codes.py`, `run_blind256.py` | the new code, code comparison, blind results |
| `sim/rx.py`, `stress.py`, `run_band.py` | realistic receiver, stress tests, interference tests |
| `sim/run_known.py` | known-bits test |
| `c/`, `rx/` | the modem: transmitter in C, receiver in Rust |
| `tools/`, `vectors/` | table and vector export, end-to-end tests; the frozen test vectors |
| `sim/hf_channel.py` | copied from Rembrandt/Mondrian |
| `sim/results*.json` | raw results. `results_study.json` came from an earlier version of `run_study.py` with a bisection search; its -8.0 entries mean not reached |
