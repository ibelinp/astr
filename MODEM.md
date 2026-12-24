# ASTR modem: first working version

A transmitter in C and a receiver in Rust. It works on audio files and live audio. It has been
tested in simulation and in a first short test on the air. The exact format is in [SPEC.md](SPEC.md), the reasons for it in [DESIGN.md](DESIGN.md).

## Build

    make -C c
    cd rx && cargo build --release

Tests: `make -C c test` and `cd rx && cargo test`. Both check against `vectors/frames.txt`, which comes from the
Python reference. Anyone writing another encoder can use the same file, and `vectors/packets.txt` for the telemetry. `python3 tools/check_spec.py` checks that SPEC.md agrees with it.

## Send

    c/astr-tx -c N4IP -n 11 -p 28.5,-81.2 -a 12340 -t -41 -b 3.72 -f 1500 -r 4 -o burst.wav

`-p` also takes a grid square of 4, 6 or 8 characters, such as `-p EL98hr`, and then sends the middle of it.

The first form is a balloon. `-T` makes it something else, and what you leave out is sent as not measured:

    c/astr-tx -c N4IP-1 -T buoy -p EL98 -t 18.35 -w 1.2 -W 7 -s 0.8 -C 135 -b 3.9
    c/astr-tx -c N4IP-2 -T beacon -p EL98hr -a 30 -i home -d 20 -A dipole
    c/astr-tx -c N4IP-3 -T moving -p EL98hr -i car -s 96 -C 270
    c/astr-tx -c N4IP-4 -T aircraft -p EL98hr -i glider -a 1450 -s 110 -C 80 -v 2.5

Other kinds of packets:

    c/astr-tx -c PJ4/N4IP-4 -N 1                                      the callsign in full
    c/astr-tx -c N4IP-4 -q voltage=12.34,current=0.25,humidity=61     up to 5 sensor readings
    c/astr-tx -c N4IP-4 -m "HELLO WORLD"                              text, 15 characters
    c/astr-tx -c N4IP-4 -m "QSL 73" -M K1JT -k 3                      9 characters to one station, or to all with -M ALL
    c/astr-tx -c N4IP-4 -L "A LONGER TEXT IN PARTS" -K 1 -k 5         part 1 of a long text, then the same with -K 2
    c/astr-tx -c N4IP-4 -F 1023 -X 80402580c00000000000               80 bits of your own, see formats

A callsign that is not of the usual form goes out as a code, so send the full one first and then at least every 10 minutes.
The names of the sensor quantities are in SPEC.md, with `_` for each space. Without `-o` you get the payload and tones, and `astr-rx --explain PAYLOAD` puts a payload in words.

The first form makes a WAV file to play into an SSB transmitter on upper sideband. `-f` is the audio frequency of the lowest tone;
the signal reaches 80 Hz above it. `-r` is how many times the 20 s burst is sent. Without `-o` it prints the 100 tones.
It is a constant-amplitude signal at full duty for its whole length, so watch the transmitter's heat and keep ALC off.

## Receive

    astr-rx recording.wav
    astr-rx --json recording.wav
    some-audio-source | astr-rx --rate 12000 -

To send what you hear to a server, add your station's details to that last form:

    some-audio-source | astr-rx --rate 12000 --report https://SERVER/api/v1/reports --callsign N4IP --grid EL98 --dial 14095600 -

ASTR is on the WSPR dial frequencies, such as 14.0956 MHz on 20 m. SPEC.md has the list. Packets wait and are sent again if the network is down. The format is open, see [REPORTING.md](REPORTING.md).
To use the receiver as a library without this, build with `--no-default-features`.

`--formats formats` shows custom packets with names and units, from the files in the folder [formats](formats).

Live input takes raw 16-bit mono audio and runs continuously. A burst may start at any moment. New audio is searched every
10 s, so a decode appears up to about 10 s after the burst ends. With repeats it tries one burst alone, then two and four added
together, so a strong signal comes out after the first 20 s. `--candidates 40` halves the work on a slow computer.

## On a microcontroller

Copy `c/astr.c`, `astr.h` and `astr_tables.h`. No allocation, no floating point, about 9 kB of code and tables on a Mac build with every kind of packet. The linker can leave out those you do not use.

    astr_report r;
    astr_init(&r, ASTR_BALLOON, "N4IP", 11);            /* everything not measured */
    r.gps = 3; r.lat_e7 = 285000000; r.lon_e7 = -812000000; r.altitude_m = 12340;
    uint8_t payload[16], tone[100];
    astr_pack(&r, payload);
    astr_encode(payload, tone);
    uint32_t base = dial_hz + astr_pick_offset_hz(random_number);
    /* every 200 ms: transmit base + 5 * tone[i] Hz */

`astr_pack_sensor()`, `astr_pack_text()`, `astr_pack_long_text()`, `astr_pack_message()`, `astr_pack_name()` and `astr_pack_custom()` make the other packets.

`astr_si5351_plan()` gives the Si5351 PLL settings with exact 5 Hz steps. Change only the PLL fraction between tones and do not reset the PLL,
so the phase stays continuous. It also picks an output divider with which a tone that is only half written to the chip hardly disturbs the phase.
On a few frequencies no divider does, and then it returns 2: pick another frequency. `c/si5351.c` does this for any processor that can write over I2C, and [examples/esp32s3](examples/esp32s3) uses it.
This has not been tried on a chip yet, only on a simulated one.

## Measured

Each burst goes from the C encoder through a separate HF channel simulator into an 8 kHz audio file, then into the Rust receiver,
which is told nothing. SNR is in 2500 Hz. `tools/end_to_end.py` and `tools/crowd.py` repeat these tests.

| Sent | Plain noise | Moderate fading | Poor fading |
|---|---|---|---|
| One burst, 20 s (168 each) | 99% at -22 dB, 75% at -23 | 94% at -18 dB, 72% at -20 | 96% at -17 dB, 84% at -18 |
| Four bursts, 80 s (126 each) | 94% at -27 dB, 73% at -28 | 88% at -26 dB | 83% at -25 dB |

These packets have random contents, so the receiver knows nothing about them in advance. Compared with its first version, which worked like the
Python reference, it gains about 1 dB with one burst and 1.8 dB with four in plain noise, about 1 dB in moderate fading and 0.3 dB in poor fading. Results near the edge move by several percent from run to run. Six steady carriers, each
20 dB stronger than the signals, made no difference.

Crowded band, measured with the first version: single bursts at random times and frequencies, spread over 20 dB in strength.

| On the air at once | Channel, weakest level | Weakest quarter | Next quarter | Strongest half |
|---|---|---|---|---|
| 30 | plain noise, -21 dB | 82% | 100% | 100% |
| 15 | moderate, -16 dB | 89% | 97% | 96% |
| 30 | moderate, -16 dB | 74% | 93% | 92% |

No false packets in any of this, nor in an hour and a half of pure noise. A very busy band takes about 60% of one core of the test Mac.

A steady drift does no harm up to 0.1 Hz per second with one burst (439 of 440 packets, 440 without drift) and up to 0.05 Hz per second with four copies (180 of 180). At 0.2 Hz per
second four copies lose 40% (105 of 180). In another test with single bursts all 120 were decoded at 0.2 Hz per second, at -10, -16 and -19 dB, and 110 of 120 at 0.3. At 0.6 nothing was.

Known oddities: the SNR shown reads low above about 0 dB and means nothing for a noise-free file. A strong signal sent four times is reported once for
each burst, so whatever collects the packets should drop duplicates. A packet can be put together from 3 of its 4 bursts; it is reported as 4 copies. Ninety noise-free files with random settings all decoded from their first burst.

## How it hears weak signals

A packet that decodes at once is done. For the others the receiver goes on, with everything in `rx/src/receiver.rs` (`follow`) and `codec.rs`:

1. **It follows the phase.** The transmitter's phase is continuous, so from the sync tones the receiver knows roughly the phase and strength of the
   tones in between. It decodes, uses what it now thinks of each tone to follow the signal better, and decodes again, as long as that helps.
   This is the largest gain. It needs a transmitter that keeps its phase: jumps of 20 degrees between tones cost little, 60 degrees much.
2. **It tries the likeliest repairs.** If the LDPC decoder gets stuck, it takes the most certain part of the packet, works out the rest from it,
   and tries some 27,000 variations. Only the best of all counts, and only if its CRC is right. (Taking any with a right CRC once let a wrong
   packet through.)
3. **It remembers who it heard.** The next packet of a balloon has the same callsign and node, and nearly the same position, height, temperature
   and voltages. The receiver uses that as a hint for up to 3 hours, never as a fact: other values still get through, and the CRC decides.
   `report.rs` says for each field how much it usually changes.

Made-up balloons with changing telemetry, 22 at a time, in 7 hours of recorded 40 m noise from one night, all new to the receiver:

| | Sent | First version | Now | Wrong |
|---|---|---|---|---|
| Steady signals | 4083 | 2616 | 3463 | 0 |
| Fading signals | 4088 | 1909 | 3183 | 0 |

After hearing such balloons, the receiver got 160 minutes of the 40 m band and 60 minutes of plain noise without any ASTR, and reported nothing.

What did not help: more candidates, more iterations, more starting points and finer timing. Eight repeats would add about 2 dB to a steady signal
and little to a fading one, for 2 minutes 40 seconds on the air.

## In real recordings

Measured with the first version of the receiver.


`tools/offair.py` hides bursts in I/Q recordings made with a real receiver and counts how many are found. The noise, the static and
the other stations are real; the bursts and their fading are computed. Strength is measured against the quiet background of each
3 kHz channel. The yardstick is ideal noise of the same strength.

| Recording | plain, -21 dB | in ideal noise | moderate fading, -17 dB | in ideal noise |
|---|---|---|---|---|
| 7.7 MHz, evening | 763 of 784 | 779 | 739 of 784 | 743 |
| 7.7 MHz, another evening | 588 of 588 | 585 | 553 of 588 | 556 |
| 14.4 MHz, morning, heavy static | 976 of 980 | 978 | 920 of 980 | 928 |

In the last one static crashes raise the average noise 7 dB above the quiet background, and they cost almost nothing. Most of
the losses in the first one are in a single channel with another station on it. No false packet was reported.
These are three short recordings, 6 minutes in all, so they say little about other bands and places.

## On the air

First test on 23 December 2026 UTC, 20 m, at night. A signal generator with a small antenna sent single bursts, and an Icom IC-7300MK2 about 60 m away
received them on 14.0956 MHz USB. The path is short, so this tests the radio, its gain control and the real noise of the band, but not fading.
Each run has 248 different packets in 6 minutes: a crowd of about 12 at a time at random places, then groups on top of each other. The strengths in the table are for the third run.

| Sent | Strength | Decoded |
|---|---|---|
| Crowd, 120 packets | -22 to -8 dB | 117 |
| 8 pairs within 10 Hz, equally strong | -18 to -16 dB | 16 of 16 |
| 8 pairs within 10 Hz, one 6 dB stronger | the weaker one -18 to -16 dB | 16 of 16 |
| 8 pairs on the same frequency at the same time, equally strong | -18 to -16 dB | 15 of 16 |
| 8 pairs on the same frequency at the same time, one 6 dB stronger | the weaker one -18 to -16 dB | 16 of 16 |
| 8 groups of 4 within 10 Hz, equally strong | -18 to -16 dB | 32 of 32 |
| 8 groups of 4 within 10 Hz, one 10 dB stronger | the weaker ones -18 to -16 dB | 32 of 32 |

That is 244 of 248. The same signal added to a recording of the band gave 240. The strengths are good to about 1 dB. Two earlier runs with 5 dB less power gave 132 and 123, and simulation gives
110 to 155 at that strength. No false packet was reported in any run.

That was the first version of the receiver. The same recordings and three from 40 m the same night, decoded again with the present one:

| Recording | Sent | First version | Now |
|---|---|---|---|
| 20 m, two runs at 5 dB less power | 496 | 255 | 407 |
| 20 m, third run | 248 | 244 | 246 |
| 40 m, about 9 microwatts for all signals together | 150 | 150 | 150 |
| 40 m, 5 dB less | 172 | 51 | 91 |
| 40 m, 8 dB less | 152 | 4 | 28 |

Nothing wrong was reported by either. The contents of these packets were made up at random, so remembering stations hardly helped.

## Not done yet

- A long path with real fading, and a transmitter with an Si5351.
- Repeats must follow each other without a gap, and 8 repeats are not supported.
- The 64-bit short packet. Its sync tones are reserved in SPEC.md.
- Command packets have no layout and are shown as hex.
- A balloon-sized receiver.
