<p align="center"><img src="docs/banner.png" alt="ASTR: weak-signal telemetry on shortwave"></p>

<p align="center"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-ff6a45?style=flat-square&labelColor=07112a"> <img alt="Transmitter in plain C99" src="https://img.shields.io/badge/transmitter-plain_C99-1c7796?style=flat-square&labelColor=07112a"> <img alt="Receiver in Rust" src="https://img.shields.io/badge/receiver-Rust-e6d9b8?style=flat-square&labelColor=07112a"> <img alt="Public preview 0.4" src="https://img.shields.io/badge/status-preview_0.4-5fd0d6?style=flat-square&labelColor=07112a"></p>

<p align="center"><b><a href="SPEC.md">The signal</a></b> &nbsp;·&nbsp; <b><a href="MODEM.md">Send and receive</a></b> &nbsp;·&nbsp; <b><a href="REPORTING.md">Share what you hear</a></b> &nbsp;·&nbsp; <b><a href="DESIGN.md">Why it works this way</a></b></p>

<p align="center">by Pieter Ibelings (N4IP) and Claude</p>

ASTR lets a very small radio tell the world where it is and how it is doing. The letters stand for Asynchronous Signal Telemetry
Reporter, and you say it like *astra*, the Latin word for stars.

Think of a party balloon with a tracker lighter than a coin, drifting around the planet at 12 km. Or a
buoy in the middle of the ocean, or a weather sensor on a mountain with no phone coverage. Each one sends a short
burst on shortwave. Somewhere, maybe an ocean away, a radio amateur's receiver picks it up.

<img src="docs/weak.png" alt="A strong ASTR signal is easy to see. The same packet at -21 dB cannot be seen in the noise, but it decodes completely.">

Both pictures hold the same packet. On the right you can't see it and you wouldn't hear it, but the
receiver gets every bit.

> [!NOTE]
> This is public preview 0.4, for trying things out. The packets may still change before version 1.0, and then old and new versions will not
> understand each other, so please don't fly it yet. In its first test on the air a receiver 60 meters away decoded 244 of 248 packets,
> many of them sent on top of each other. Tests over long distances come next. If you try it, tell us how it went under
> [Issues](https://github.com/ibelinp/astr/issues).

## Why another mode

Balloon trackers have used WSPR for years because it gets through when nothing else does. But WSPR was
made to study propagation, not to carry telemetry. A message has room for a callsign, a rough location and a power
level, so people hide their altitude and temperature in made-up callsigns and power levels. It also needs an exact
clock, and every message takes almost two minutes.

ASTR was made for telemetry from the start. You use your own callsign and nothing else. Every packet carries it, with a
number from 0 to 15 so you can have several trackers in the air, such as N4IP-4. Longer callsigns such as PJ4/N4IP work too. They go
out as a short code, and a separate packet every few minutes gives the full name.

| | WSPR | FT8 | ASTR |
|---|---|---|---|
| Made for | studying propagation | quick contacts | telemetry |
| In one message | 50 bits | 77 bits | 128 bits |
| What fits | callsign, 4-character grid, power | two callsigns and a report | callsign, position to about 20 m, altitude, speed, climb, temperature, battery, solar |
| Time for one message | 120 seconds | 15 seconds | 20 seconds, or 80 for more range |
| When it can start | on even minutes, with an exact clock | every 15 seconds, with an exact clock | any time |
| Weakest signal in steady noise | about &minus;30 dB in 120 seconds | about &minus;21 dB in 15 seconds | about &minus;23 dB in 20 seconds, &minus;28 dB in 80 |

If you know FT8 you know what to expect. One ASTR burst gets through at about the same signal strength, perhaps 2 dB weaker, and it
carries more. The FT8 and WSPR figures are the ones usually quoted, where about half the messages get through. Ours come from
simulation, where one burst decodes 99% of the time at &minus;22 dB and 75% at &minus;23 dB.

WSPR still digs deeper on a quiet path, and that is a fair trade to know about. It spends six times as
long to send less than half as much. On a path that fades, the gap gets smaller.

The position is a latitude and longitude in steps of about 20 m. A 6-character grid square is several kilometers across,
so there is no need to send one. Any grid can be worked out from the position, and a fixed beacon can simply be given its grid.

## Send more than a position

A tracker can mix several kinds of packets, and they all end up with the same callsign and number.

- **Position**: the everyday packet. It comes in five kinds, each with the readings that suit it: balloon, buoy, fixed beacon, aircraft, and
  one for whatever moves on land and water, such as a car, a boat or a goat.
- **Sensors**: five readings in each packet, and up to 32 pages of them. Volts, amps, humidity, pressure, wind, rain, sunlight, water level,
  radiation and more. Each reading says what it is, so anyone can read it without asking you first.
- **Text**: 15 characters in one packet, or up to 104 spread over eight.
- **Message**: 9 characters to one station, or to everybody.
- **Custom**: 80 bits that mean whatever you like. A small [format file](formats) tells receivers how to show them.

```bash
c/astr-tx -c N4IP-4 -q voltage=12.34,current=0.25,humidity=61,pressure=1013 -o sensors.wav
```

There is room for more kinds later. A receiver keeps every packet exactly as it came in, also a kind it does not know yet, and every packet with a position
begins the same way, so even an old receiver can put a new kind on the map.

## Easy to transmit

The signal is one tone at a time. It steps between 16 tones that sit 5 Hz apart, five steps a second, always at the same
strength.

That means a tracker needs no audio, no mixer and no linear amplifier. A small processor and an Si5351 clock chip
can do it. The processor looks up the next tone and changes the frequency, five times a second. That is
the whole transmitter.

The code for it is a few small C files with no floating point and no memory allocation. It takes your telemetry
and gives you 100 numbers from 0 to 15. It also works out the settings that make the Si5351 step exactly 5 Hz.

```c
astr_report r;
astr_init(&r, ASTR_BALLOON, "N4IP", 11);      /* nothing measured yet */
r.gps = 3; r.lat_e7 = 285000000; r.lon_e7 = -812000000; r.altitude_m = 12340;
uint8_t payload[16], tone[100];

astr_pack(&r, payload);
astr_encode(payload, tone);      /* now send each tone for 200 ms */
```

There is an [example beacon for the ESP32-S3](examples/esp32s3). It works on a simulated Si5351 but has not been on a real board yet.
The ASTR and Si5351 parts are separate from the rest, so they can move to an nRF52, an STM32 or a Raspberry Pi Pico.

## How the signal works

<img src="docs/signal.png" alt="One packet drawn as frequency against time: 100 tones over 20 seconds and 80 Hz. Three groups of 8 sync tones stand at the start, the middle and the end, with 38 data tones in each gap.">

| | |
|---|---|
| Modulation | 16-tone FSK with continuous phase and constant strength |
| Speed | 5 tones a second, 200 ms each |
| Spacing | 5 Hz, so the whole signal is 80 Hz wide |
| One burst | 100 tones in 20 seconds: 76 for data and 24 for sync |
| Payload | 128 bits, plus a 24-bit CRC |
| Error correction | LDPC, rate 1/2, over GF(256) |

**Spacing.** The tones sit exactly as far apart as they change per second. That is the closest they can be without
disturbing each other. Sixteen tones carry 4 bits each. More tones need less power for each bit but take more room, and 16 is a good middle.

**Sync.** Three groups of 8 tones, at the start, in the middle and at the end, always play the same known patterns. The receiver looks for them at
every moment and every frequency. That is why nobody needs a clock. With three groups, a fade can swallow one of them and
the packet still gets through. They also tell the receiver the timing to about a thousandth of a second.

**Error correction.** The 128 bits and the CRC make 19 bytes. The LDPC code turns them into 38 bytes, so half of what is sent is there to repair the
other half. FT8 uses an LDPC code too, but on single bits. Ours works on whole bytes, and each byte is sent as two tones in a row. The
receiver can then judge the two tones together, which helps with weak signals. In our simulations this was worth about 2 dB over an
ordinary LDPC code and judging one tone at a time.

**CRC.** After the repair, 24 check bits tell whether the packet is right. A wrong one slips through about once in 16 million
tries, so a receiver can listen day and night without inventing balloons.

**Repeats.** For more range the tracker sends the same 20 seconds two or four times. The receiver adds the copies together before decoding.
Four copies gain about 5 dB in steady noise, and more when the signal fades.

## Easy to receive

Any shortwave receiver with upper sideband and a computer will do. The receiver listens to the whole channel all the
time. It does not wait for a time slot. It decodes every burst it finds, wherever it is and whenever it
started, usually within ten seconds of the end.

```bash
make -C c && (cd rx && cargo build --release)
c/astr-tx -c N4IP -p 28.5,-81.2 -a 12340 -o test.wav
rx/target/release/astr-rx test.wav
```

**Tune to the WSPR frequency of the band**, such as 14.0956 MHz on 20 meters. WSPR uses 200 Hz in the middle of the channel. ASTR stays out of that
part and uses the room on both sides, so one receiver can listen for both. The [specification](SPEC.md) lists the frequencies.

Beacons pick a random spot in the channel, so many can share it. With 30 bursts on the air at once in plain
noise, about 95% of them decoded.

## How well it works

| Sent | Steady noise | Moderate fading | Poor conditions |
|---|---|---|---|
| Once, 20 seconds | 99% at &minus;22 dB | 94% at &minus;18 dB | 96% at &minus;17 dB |
| Four times, 80 seconds | 94% at &minus;27 dB | 88% at &minus;26 dB | 83% at &minus;25 dB |

This is the share of packets decoded, from sound file to telemetry, with the receiver told nothing about where to
look. Signal strength is measured in 2500 Hz of noise, the same way WSPR and FT8 do it. In more than an hour and a half of
pure noise it never made up a packet. We also hid packets in three real shortwave recordings, one of them full of static
crashes, and it decoded nearly as many as in ideal noise. Most of the losses came where another station was right on top. All the numbers are in [MODEM.md](MODEM.md).

## Listen with the Mac app

The [ASTR app for the Mac](https://github.com/ibelinp/astr/releases/download/v0.4/ASTR-0.1.0.dmg) decodes ASTR and WSPR at the same time, from the sound of your receiver, and shows
the stations on a globe. It runs on Apple and Intel Macs with macOS 13 or newer. It is an early version. One for Windows is planned.

## See it on a map

The live map is at [astr.rfcake.com](https://astr.rfcake.com). For now it shows mostly WSPR stations. ASTR stations appear there as receivers begin to
report them, and [REPORTING.md](REPORTING.md) says how a receiver does that.

## Build it into your own project

That is what this repository is for. Use the code, or write your own in any language. The [specification](SPEC.md) has
everything you need, and [test packets](vectors) for the tones and for every kind of telemetry tell you when you have it right.

| | |
|---|---|
| [SPEC.md](SPEC.md) | the signal, bit by bit |
| [MODEM.md](MODEM.md) | how to use the programs, and what was measured |
| [REPORTING.md](REPORTING.md) | how receivers send what they hear to a map or a database |
| [DESIGN.md](DESIGN.md) | the study behind the choices, with the things that did not work |
| [c](c) | transmitter library and a tool that makes sound files |
| [rx](rx) | receiver program and library |
| [sim](sim), [tools](tools) | simulations and tests |

## License

MIT. Do what you like with it, in the air or on the ground.
