# ASTR specification

ASTR: Asynchronous Signal Telemetry Reporter.

**Version 0.4, draft, 2026-12-23.** The packets changed since 0.3 and may change again until version 1.0. Do not fly it yet.
Version 1.0 will be frozen.

This document is enough to write a compatible transmitter or receiver. `vectors/frames.txt` holds test vectors.
The reasons behind the choices are in [DESIGN.md](DESIGN.md).
"Must" marks what compatibility needs. "Should" is advice.

## 1. Summary

| | |
|---|---|
| Modulation | 16-tone FSK, continuous phase, constant amplitude |
| Tone length | 200 ms (5 baud) |
| Tone spacing | 5 Hz, 80 Hz occupied |
| Burst | 100 tones, 20.0 s: 24 sync, 76 data |
| Payload | 128 bits |
| Error detection | CRC-24 |
| Error correction | LDPC (38,19) over GF(256), one code symbol per pair of tones |
| Start time | any moment, no clock needed |
| More range | the same burst sent 2 or 4 times |

The steps from payload to tones: whiten the 16 payload bytes and add 3 CRC bytes (section 2), encode to 38 bytes (section 3),
split into 76 tones and insert 24 sync tones (section 4), transmit (section 5).

## 2. Whitening and CRC

Each payload byte is XORed with the byte at the same place in this pattern, given in hexadecimal. Without this, a payload with many
zeros would become one long tone, which is harder to receive. The pattern is the first 128 bits of the fraction of pi.

<!-- table: white -->
```
24 3f 6a 88 85 a3 08 d3 13 19 8a 2e 03 70 73 44
```

A receiver applies the same XOR after decoding, to get the payload back.

CRC-24 as in OpenPGP: polynomial 0x864CFB, initial value 0xB704CE, most significant bit first, no reflection, no final XOR.
The CRC of the ASCII text `123456789` is 0x21CF02.

It is computed over the 16 whitened bytes. The 19 **information symbols** u[0..18] are the 16 whitened bytes in order,
followed by the CRC, most significant byte first.

## 3. Error correction

Arithmetic is in GF(256), with bytes as polynomials over GF(2) modulo x^8 + x^4 + x^3 + x^2 + 1 (0x11D).
Addition is XOR.

The codeword is 38 symbols w[0..37]. The information symbols go to these positions, u[0] first:

<!-- table: info -->
```
0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18
```

Each remaining position holds a parity symbol: w[p] = g0\*u[0] + g1\*u[1] + ... + g18\*u[18].
Each row is the position p, then g0 to g18 in hexadecimal:

<!-- table: parity -->
```
37: 67 30 4b 6e 8b 01 50 6c 19 06 8b 4d bf cf a8 b2 e7 79 51
36: 79 5c c3 27 16 44 00 2a 6a 85 1a 83 db b6 04 70 c4 d2 a0
35: c9 93 dd 75 90 e0 00 2e 5f f8 5f eb 91 eb e9 ae b3 e8 77
34: fe 26 11 a3 ef f3 00 3d ef e6 ef b3 6f 12 15 57 31 ae 7d
33: 0c 40 d9 60 39 7b 48 7e 67 07 39 67 01 63 6f 85 47 17 33
32: f9 15 48 9b b1 0d b7 86 b5 2e b1 b5 dc e2 cd b9 14 6f ba
31: 0e c7 e0 b4 48 e1 54 6b 0c 7c 5b fb d8 fd f3 57 d7 9f b5
30: d5 47 bb 89 07 d3 00 3a 07 6c 07 3e ee 3e 97 2f 05 f6 48
29: 72 d8 e7 65 c8 f9 00 80 c8 15 c8 49 b5 81 ec d7 46 b3 12
28: 65 fc 47 5e 75 42 00 4b 3c 91 2a 30 f9 2e 35 16 ac b9 5b
27: aa 2e ac 90 c9 d4 e2 25 fb c2 c9 fb e0 9d 37 ad ec 47 36
26: 71 ae b4 5b 77 d1 00 38 a9 dc a9 0a cb 49 6f 40 b0 d3 3e
25: 12 aa cb 90 d9 3e fc bd d9 84 d9 14 8d 1a ea 5e de bc 97
24: b7 d6 d7 d1 60 46 00 d9 60 f4 60 58 5c 38 b2 10 d8 20 69
23: 8f 07 18 11 aa e5 09 c6 68 64 7b d2 1e e6 69 33 6c 66 ec
22: 4c 81 8d a5 ba 0f 00 c5 ba bd ba 87 b7 3d 0b c4 c6 9d d6
21: e8 e9 c9 13 21 e4 59 aa 71 62 21 71 16 29 5f 81 8b 1f bd
20: a2 85 f2 60 cb 86 92 42 4a 33 44 fa f1 df 7d 0e 96 5d 14
19: 33 45 0a b5 89 05 00 f7 3f 2b 3f d3 cd d3 5b 4a 2d 1f 32
```

A receiver uses the sparse form of the same code. In each of these 19 checks, the sum of the four products is zero.
`12*a7` means w[12] multiplied by hexadecimal a7:

<!-- table: checks -->
```
 0:  2*15  10*81  23*53  37*3b
 1:  9*b8  15*89  22*65  29*a5
 2:  6*6a   9*31  25*cc  34*1d
 3:  2*4a  14*99  21*6e  33*d7
 4:  4*96  17*21  19*7f  30*a0
 5:  7*ec  13*25  24*dc  34*04
 6:  4*f9  15*c6  23*73  31*16
 7:  5*99  13*95  26*b1  35*d5
 8:  0*c4  17*80  28*f7  36*13
 9:  7*e9  12*53  20*3b  31*2e
10:  0*d5  16*b9  24*cd  29*22
11:  8*01  18*21  25*7d  32*47
12:  6*ca  14*92  20*ff  36*7b
13:  5*f2  11*49  22*e2  30*a2
14:  1*20  11*b0  27*69  37*86
15:  3*72  12*a1  27*b4  33*a8
16:  8*b0  10*fb  26*f6  28*64
17:  3*0b  18*c5  19*25  35*21
18:  1*99  16*fe  21*fa  32*d4
```

## 4. Tones

Every codeword symbol becomes two tones, numbered 0 to 15: the high four bits first, then the low four bits.
w[0] comes first. The burst is:

| Tones | Content |
|---|---|
| 0 to 7 | sync A |
| 8 to 45 | w[0] to w[18] |
| 46 to 53 | sync B |
| 54 to 91 | w[19] to w[37] |
| 92 to 99 | sync C |

The sync tones, one block per line, A, B and C:

<!-- table: sync -->
```
6 12 10 0 2 14 8 4
8 14 6 4 0 10 12 2
12 8 10 0 4 2 14 6
```

## 5. Transmission

- Tone t is sent at F + 5t Hz for exactly 200 ms. F is the frequency of tone 0. Tone 15 is the highest: do not invert the
  spectrum. With SSB equipment that means upper sideband on every band.
- Tones must follow each other without gaps, at constant amplitude, and the phase must be continuous. Random phase
  jumps between tones cost about 1.3 dB in plain noise.
- The amplitude may rise and fall over up to 10 ms at the very start and end.
- A burst may start at any time.
- Tone spacing should be within 0.01 Hz. The absolute frequency matters only for staying in the band segment.
- Drift should stay below 0.1 Hz per second for single bursts and below 0.05 for 2 or 4 copies, and a sudden step below 0.5 Hz. More than that costs sensitivity.

### Repeats

For more range, the whole burst is sent 1, 2 or 4 times. All copies in a group must be identical: same payload, so
the same 100 tones, and the same F. They must follow each other with no gap: copy n starts 20.0 s after copy n-1.
A receiver decodes from one copy if it can, and otherwise adds two or four.

### Frequency choice

A node should pick F at random for each group, with a different sequence in each node, and keep it for the whole group.
Within a 3 kHz upper-sideband channel, F should be 305 to 1320 Hz or 1630 to 2620 Hz above the dial frequency.

ASTR uses the WSPR dial frequencies, upper sideband. WSPR stays between 1400 and 1600 Hz, with room for its slow form WSPR15 up to 1625 Hz, and ASTR must keep out of
that part. One receiver can then listen for both.

| Band | Dial, MHz | ASTR tones, MHz | |
|---|---|---|---|
| 160 m | 1.8366 | 1.8369 to 1.8393 | |
| 80 m | 3.5686 | 3.5689 to 3.5713 | |
| 60 m | 5.2872 or 5.3647 | dial + 0.3 to 2.7 kHz | depends on the country; the upper part may be outside the band |
| 40 m | 7.0386 | 7.0389 to 7.0413 | |
| 30 m | 10.1387 | 10.1390 to 10.1414 | FT4 is just above, from 10.1402 |
| 20 m | 14.0956 | 14.0959 to 14.0983 | |
| 17 m | 18.1046 | 18.1049 to 18.1073 | FT4 uses 18.1042 to 18.1070 |
| 15 m | 21.0946 | 21.0949 to 21.0973 | |
| 12 m | 24.9246 | 24.9249 to 24.9273 | |
| 10 m | 28.1246 | 28.1249 to 28.1273 | |
| 6 m | 50.2930 | 50.2933 to 50.2957 | |
| 2 m | 144.4890 | 144.4893 to 144.4917 | |

On 30 m a node should use 305 to 1320 Hz, which is below FT4. The rules differ between countries, so check that you may transmit there.

A node should leave its frequency quiet most of the time, for example 80 s of transmission every 10 minutes. The operator is responsible for
following the rules that apply, including those on unattended transmission and identification.

## 6. Payload

The payload is one 128-bit number, most significant bit first: the first field starts at the top bit of byte 0. All fields are
unsigned, most significant bit first.

### Common part, in every packet

| Bits | Field | Meaning |
|---|---|---|
| 1 | direction | 0 from a node, 1 to a node |
| 1 | listening | 1 if the node listens after this group. The timing of that window is not defined yet |
| 4 | type | see below |
| 28 | callsign | see below |
| 4 | node | 0 to 15, tells apart several nodes with one callsign: the 4 in N4IP-4 |
| 90 | body | depends on the type |

| Type | Name | For |
|---|---|---|
| 0 | balloon | position, altitude, speed, climb, temperature, battery, solar |
| 1 | buoy | position, water temperature, waves, drift, battery |
| 2 | beacon | a fixed station: position, height, what it is, power, antenna, temperature, battery |
| 3 | text | 15 characters |
| 4 | sensor | any 5 readings out of 42 quantities |
| 5 | command | to a node. Not defined yet |
| 6 | name | long callsigns such as PJ4/N4IP |
| 7 | custom | 80 bits of your own, with a number that says how to read them |
| 8 | moving | on land and water, such as a car or a boat: position, altitude, speed, course, battery |
| 9 | message | 9 characters to one station, or to everybody |
| 10 | long text | up to 104 characters in up to 8 packets |
| 11 | aircraft | position, altitude, speed, course, climb, battery |
| 12, 13 | free | for later, with a position |
| 14 | free | for later |
| 15 | extension | the first 6 bits of the body are a further type, 0 to 63. None is defined yet |

A node may mix types: a balloon can send its position most of the time, its sensors now and then, and a text once an hour.
All packets with the same callsign bits and node number belong to one thing.

These rules keep old receivers useful when new types come:

1. The common part never changes.
2. A type, once released, never changes its meaning. Something better gets a new number.
3. Types 0, 1, 2, 8 and 11 begin their body with the same position part, and 12 and 13 will too.
4. Bits without a meaning are sent as 0 and ignored by receivers.
5. A receiver must accept a packet of a type it does not know. It shows the common part and the raw payload, and for types 12 and 13 the position.

### Callsign

The callsign is written in six places, padded with spaces, so that its digit falls in the third place: ` N4IP ` or `AA0AAA`.
A callsign whose third character is a digit starts in the first place. Otherwise its second character must be
a digit and it starts in the second place.

| Place | Allowed | Value |
|---|---|---|
| 1 | space, 0-9, A-Z | 0, 1-10, 11-36 |
| 2 | 0-9, A-Z | 0-9, 10-35 |
| 3 | 0-9 | 0-9 |
| 4, 5, 6 | space, A-Z | 0, 1-26 |

    number = ((((v1*36 + v2)*10 + v3)*27 + v4)*27 + v5)*27 + v6

A space may not be followed by a letter in places 4 to 6.

Any other callsign, such as PJ4/N4IP, N4IP/P or GB100ABC, is sent as a code. It may have 3 to 12 characters, A-Z, 0-9 and /, with at least one letter and one digit.

    number = 262177560 + (CRC-24 of its characters in ASCII, lowest 22 bits)

The CRC is the one of section 2. A callsign that fits the six places must never be sent as a code. Numbers from 266371864 up are reserved.

A node that sends a code must send a name packet first of all, and then at least every 10 minutes while it transmits.
Until a receiver has heard one, it shows the code as `?` and six hexadecimal digits. Whoever collects packets can put the name to earlier ones too.
Two callsigns can have the same code, but with 4 million codes that is rare. The latest name packet counts.

### Name body (type 6)

| Bits | Field | Meaning |
|---|---|---|
| 63 | callsign | 12 places, padded with spaces at the end: number = ((v1*38 + v2)*38 + ...) + v12, with space 0, 0-9 1-10, A-Z 11-36, / 37 |
| 4 | what | the type of its position packets: 0, 1, 2, 8 or 11 |
| 23 | reserved | 0, ignored by receivers |

A receiver must ignore a name packet whose callsign does not lead to the number in its common part.

### Position part (types 0, 1, 2, 8, 11, and later 12 and 13)

| Bits | Field | Sent value |
|---|---|---|
| 20 | latitude | floor((degrees + 90) * 2^20 / 180), about 19 m steps |
| 21 | longitude | floor((degrees + 180) * 2^21 / 360), about 19 m steps at the equator |
| 2 | GPS | 0 no position, 1 old position, 2 2D fix, 3 3D fix |
| 3 | group | changes with every new group, 0 to 7 and round again |

Positions beyond the limits are sent as the nearest limit. A receiver adds half a step to latitude and longitude, to land in the middle of the cell.
When GPS is 0 it must ignore both. The position is the one at the start of the first copy: an airliner moves 5 km during one burst.

The same packet may be heard several times, by one receiver or by many. Identical payloads close together in time are one report.

After these 46 bits come the fields of the type, in the order of the tables below. For all of them:

- value = lowest + step * number, rounded to the nearest step. Values outside the range are sent as the nearest limit.
- **The highest number a field can hold means "not measured"**, or not known. The "highest" value in the tables is one step below that.
- Course is where it moves to, clockwise from true north, in steps of a circle divided by 63 or 127: number = round(degrees * 63 / 360), and 63 becomes 0.
- The numbers of "what" and "antenna" are places in the lists further down. A receiver shows one it does not know as a bare number.

**Balloon (0)**, 90 bits

<!-- table: body 0 -->

| Bits | Field | Unit | Lowest | Step | Highest |
|---|---|---|---|---|---|
| 12 | altitude | m | 0 | 10 | 40940 |
| 7 | speed | km/h | 0 | 4 | 504 |
| 5 | climb | m/s | -8.0 | 0.5 | 7.0 |
| 7 | temperature | C | -90 | 1 | 36 |
| 7 | battery | V | 2.000 | 0.025 | 5.150 |
| 6 | solar | V | 0.0 | 0.1 | 6.2 |

**Buoy (1)**, 87 bits, then 3 without a meaning. Speed and course are its drift.

<!-- table: body 1 -->

| Bits | Field | Unit | Lowest | Step | Highest |
|---|---|---|---|---|---|
| 10 | water | C | -5.00 | 0.05 | 46.10 |
| 8 | waves | m | 0.0 | 0.1 | 25.4 |
| 5 | wave period | s | 0 | 1 | 30 |
| 6 | speed | km/h | 0.0 | 0.1 | 6.2 |
| 6 | course | deg | 0 | 360/63 | 354 |
| 6 | battery | V | 2.00 | 0.05 | 5.10 |

**Beacon (2)**, 85 bits, then 5 without a meaning. Altitude is above the sea.

<!-- table: body 2 -->

| Bits | Field | Unit | Lowest | Step | Highest |
|---|---|---|---|---|---|
| 10 | altitude | m | 0 | 5 | 5110 |
| 5 | what | | 0 | 1 | 30 |
| 6 | power | dBm | -10 | 1 | 52 |
| 4 | antenna | | 0 | 1 | 14 |
| 7 | temperature | C | -90 | 1 | 36 |
| 7 | battery | V | 2.000 | 0.025 | 5.150 |

**Moving (8)**, 81 bits, then 9 without a meaning

<!-- table: body 8 -->

| Bits | Field | Unit | Lowest | Step | Highest |
|---|---|---|---|---|---|
| 10 | altitude | m | 0 | 5 | 5110 |
| 8 | speed | km/h | 0 | 1 | 254 |
| 6 | course | deg | 0 | 360/63 | 354 |
| 5 | what | | 0 | 1 | 30 |
| 6 | battery | V | 2.00 | 0.05 | 5.10 |

**Aircraft (11)**, 90 bits

<!-- table: body 11 -->

| Bits | Field | Unit | Lowest | Step | Highest |
|---|---|---|---|---|---|
| 12 | altitude | m | 0 | 10 | 40940 |
| 8 | speed | km/h | 0 | 4 | 1016 |
| 7 | course | deg | 0 | 360/127 | 357 |
| 7 | climb | m/s | -31.5 | 0.5 | 31.5 |
| 4 | what | | 0 | 1 | 14 |
| 6 | battery | V | 2.00 | 0.05 | 5.10 |

This is for fun and for following a flight. It is not for navigation, collision avoidance or emergencies. An aircraft should prefer single bursts:
a turn slides the frequency, and four copies have to fit together over 80 seconds.

The lists, counted from 0. New entries go at the end.

<!-- table: lists -->

| Field | Entries |
|---|---|
| what, beacon | home, mountain, repeater, weather, lighthouse, school, club, test |
| what, moving | walker, bicycle, motorcycle, car, truck, boat, ship, train, animal |
| what, aircraft | airplane, glider, helicopter, drone, airship, paraglider, ultralight |
| antenna | wire, dipole, vertical, loop, beam, whip |

### Sensor body (type 4)

Five readings that explain themselves, so nobody needs to be told beforehand what a node measures.

| Bits | Field | Meaning |
|---|---|---|
| 5 | page | 0 to 31, for nodes with more than five readings |
| 5 times 6 | quantity | from the table below, 0 for an empty place |
| 5 times 11 | number | value = lowest + step * number |

Each reading is sent as its quantity followed by its number, so the order is page, quantity 1, number 1, quantity 2, and so on.
Values are rounded to the nearest step, and values outside the range are sent as the nearest limit.
A node should keep each reading on the same page and in the same place. That is what tells battery 1 from battery 2.
An empty place has number 0. A reading that is not available is sent as an empty place.

<!-- table: quantities -->

| Quantity | Name | Unit | Lowest | Step | Highest |
|---|---|---|---|---|---|
| 1 | voltage | V | 0.00 | 0.01 | 20.47 |
| 2 | high voltage | V | 0.0 | 0.1 | 204.7 |
| 3 | current | A | -1.024 | 0.001 | 1.023 |
| 4 | high current | A | -102.4 | 0.1 | 102.3 |
| 5 | power | W | 0.0 | 0.1 | 204.7 |
| 6 | small power | W | 0.000 | 0.001 | 2.047 |
| 7 | temperature | C | -100.0 | 0.1 | 104.7 |
| 8 | wide temperature | C | -273 | 1 | 1774 |
| 9 | humidity | % | 0.0 | 0.1 | 204.7 |
| 10 | pressure | hPa | 0.0 | 0.6 | 1228.2 |
| 11 | ground pressure | hPa | 900.0 | 0.1 | 1104.7 |
| 12 | wind | m/s | 0.0 | 0.1 | 204.7 |
| 13 | direction | deg | 0.0 | 0.2 | 409.4 |
| 14 | rain | mm | 0.0 | 0.1 | 204.7 |
| 15 | sunlight | W/m2 | 0 | 1 | 2047 |
| 16 | brightness | lux | 0 | 100 | 204700 |
| 17 | uv |  | 0.00 | 0.01 | 20.47 |
| 18 | level | m | -10.24 | 0.01 | 10.23 |
| 19 | distance | m | 0 | 1 | 2047 |
| 20 | co2 | ppm | 0 | 5 | 10235 |
| 21 | dust | ug/m3 | 0.0 | 0.5 | 1023.5 |
| 22 | radiation | uSv/h | 0.00 | 0.01 | 20.47 |
| 23 | magnetic | uT | -102.4 | 0.1 | 102.3 |
| 24 | acceleration | g | -10.24 | 0.01 | 10.23 |
| 25 | angle | deg | -204.8 | 0.2 | 204.6 |
| 26 | satellites |  | 0 | 1 | 2047 |
| 27 | seconds | s | 0 | 1 | 2047 |
| 28 | hours | h | 0 | 1 | 2047 |
| 29 | signal | dB | -180.0 | 0.1 | 24.7 |
| 30 | percent | % | 0.0 | 0.1 | 204.7 |
| 31 | ph |  | 0.00 | 0.01 | 20.47 |
| 32 | salinity | g/kg | 0.00 | 0.05 | 102.35 |
| 33 | frequency error | ppm | -10.24 | 0.01 | 10.23 |
| 34 | count |  | 0 | 1 | 2047 |
| 56 to 63 | number a to number h | | 0 | 1 | 2047 |

"Voltage" up to 20 V has 10 mV steps, "high voltage" goes further with coarser ones, and so on for the other pairs. "Ground pressure" is for
stations near sea level. "Seconds", "hours" and "count" are for things such as time since start, time to a GPS fix, or number of restarts. The numbers a to h mean whatever the owner says.
Quantities 35 to 55 are reserved. A receiver shows one it does not know as a bare number.

### Text body (type 3)

15 characters of 6 bits each: the ASCII code minus 32. That gives space, digits, capitals and most signs. Spaces at the end are not part of the text.

### Long text body (type 10)

| Bits | Field | Meaning |
|---|---|---|
| 3 | part | 0 to 7, this packet's place |
| 3 | last | the place of the last part |
| 4 | number | 0 to 15, a new one for each text |
| 78 | text | 13 characters as in a text body |
| 2 | | 0 |

All parts but the last carry 13 characters, spaces included. A receiver shows what it has and marks what is missing. A part higher than the last is not valid.
A text can be sent again with the same number, to fill the gaps.

### Message body (type 9)

| Bits | Field | Meaning |
|---|---|---|
| 28 | to | callsign, as in the common part. 0 is everybody |
| 4 | to node | 0 to 15 |
| 4 | number | 0 to 15, a new one for each message |
| 54 | text | 9 characters as in a text body |

Everyone can read it, as with everything here.

### Custom body (type 7)

| Bits | Field | Meaning |
|---|---|---|
| 10 | format | 0 to 1023 |
| 80 | data | what the owner likes |

The format number belongs to the callsign. The owner describes it in one small file, and a receiver that has the file shows names and units. Without it
the packet is still received and kept, and can be read later. The folder [formats](formats) has the files and explains them. A format never changes once it was
used on the air: take the next number. Format 1023 is for trying things out and may change at any time.

Use this when neither the position nor the sensor body will do.

## 7. Receiving

A receiver may work in any way. These points decide how close it gets to the measured performance:

- Search all start times and frequencies, all the time.
- Refine the start time to about 1/200 of a tone. An error turns the phase of each tone differently, and that
  spoils the next step.
- Score all 256 values of each pair of tones together, adding both tones in phase. Also try it without assuming phase, for fast fading.
- Limit how much any single tone can count: it may belong to another burst on the same frequency.
- Decode with soft values, and accept a packet only if all 19 checks and the CRC are right.
- Subtract each decoded burst and search again.
- For the last decibel or two, follow the phase through the burst with the tones decoded so far, and decode again. MODEM.md explains how.

SNR is stated in a 2500 Hz noise bandwidth: SNR = Es/N0 - 27 dB, where Es is the energy of one tone.
For what the reference receiver achieves, see [MODEM.md](MODEM.md).

## 8. Worked example

A balloon, N4IP, node 11, at 28.5, -81.2, 12340 m, 88 km/h, climb -1.5 m/s, -41 C, battery 3.72 V, solar 4.8 V, 3D fix, group 5,
direction 0, not listening.

Payload, then the 100 tones as hexadecimal digits:

<!-- table: example -->
```
001198b3eea22211907fd4d22cd63170
6ca02e84242ef23b6b012ac283665efc2fa64234bf36cb8e640ac21abe39e38115e568b95e64008f336038e1d522c8a042e6
```

`vectors/packets.txt` has more payloads with what they say, of every type and quantity.
`tools/check_spec.py` rebuilds this example and checks all test vectors using only the tables in this document.

## 9. Changes

- 0.4: every type with a position begins with the same 46 bits, so the balloon packet is in a new order. The highest number of a field means "not measured".
  Buoys and beacons have fields of their own. New: moving, aircraft, message, long text, extension, and a format number in custom packets.
  A sync pattern is reserved for short packets. The tones of a payload are as before.
- 0.3, later the same day: the dial frequencies, those of WSPR.
- 0.3: longer callsigns, with a code and a name packet. Sensor, text, name and custom bodies. Tones and position packets are as in 0.2.
- 0.2: the payload is whitened before the CRC, so every tone after the first sync block differs from 0.1. Buoys and beacons
  use the same body as balloons.
- 0.1: first draft.

## 10. Not defined yet

The body of type 5, the timing of the listening window, 8 repeats, gaps between repeats, and a faster version for VHF and UHF.

### Reserved: short packets

A packet with 64 bits instead of 128 in the same 20 seconds would be heard about 2 dB weaker in plain noise and 3 dB weaker in fading, in simulation. Its contents
are not defined. A receiver has to know the length before it can decode, so short packets will have sync tones of their own, in the same places:

<!-- table: short sync -->
```
14 8 0 10 4 6 12 2
4 8 6 14 2 12 0 10
0 8 6 12 10 14 2 4
```

Shifted in time and frequency in any way, at most 4 of these 24 tones fall on a sync tone of section 4. Do not use this pattern for anything else.
