# Formats for custom packets

A custom packet carries 80 bits that mean whatever you like, and a format number from 0 to 1023. A file in this folder says what the bits mean, so that a receiver can
show names and units. One file for each callsign and format, such as `N4IP-1023.json`:

```json
{"call": "N4IP", "format": 1023, "name": "Example", "fields": [
  {"name": "panel left",  "unit": "V",  "bits": 9,  "low": 0,    "step": 0.01},
  {"name": "charge",      "unit": "mA", "bits": 10, "low": -200, "step": 0.5},
  {"name": "heater",                    "bits": 1}
]}
```

- `fields` are in the order of the bits, the first one from the top. Together they have 80 bits or fewer. Bits left over are sent as 0.
- value = `low` + `step` * number. Without them, `low` is 0 and `step` is 1. `unit` can be left out too.
- A field has 1 to 32 bits. Names have up to 40 characters, units up to 12.
- For a callsign with `/`, use `_` in the file name. The receiver goes by what is in the file.

**Never change a format once it was used on the air.** Packets that people have kept would then say something else. Take the next number. Only 1023 is
for trying things out and may change at any time.

To send and to receive one:

    c/astr-tx -c N4IP -F 1023 -X 80402580c00000000000 -o packet.wav
    astr-rx --formats formats packet.wav

In a program for a small processor, `astr_pack_custom()` takes the format number and the 10 bytes.
