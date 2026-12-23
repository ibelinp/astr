# Reporting received packets

**Version 1, draft, 2026-12-22.** How a receiver tells a server what it heard. Any receiver program can send these reports
and anyone can run a server that takes them. The format belongs to no particular site.

## Request

One HTTPS request with a JSON body, to an address the server's operator gives:

    POST https://<server>/api/v1/reports
    Content-Type: application/json

```json
{
  "station": {
    "callsign": "N4IP",
    "grid": "EL98hr",
    "dial_hz": 14095600,
    "software": "astr-rx 0.1.0"
  },
  "packets": [
    {
      "time": 1798000000.4,
      "freq_hz": 14097012.5,
      "snr_db": -21.3,
      "drift_hz_s": 0.004,
      "copies": 1,
      "payload": "001198b3eea22211907e9a459ac62e1d"
    }
  ]
}
```

| Field | Needed | Meaning |
|---|---|---|
| `station.callsign` | yes | the receiving station: 3 to 12 letters, digits, `/` or `-`, with at least one letter and one digit |
| `station.grid` | yes | Maidenhead locator, 4, 6 or 8 characters. Four are enough if you prefer not to show where you live |
| `station.dial_hz` | no | the radio's dial frequency |
| `station.software` | no | program and version, up to 40 characters |
| `time` | yes | start of the first burst used, Unix time in seconds |
| `freq_hz` | yes | radio frequency of tone 0 at that time |
| `snr_db` | yes | in 2500 Hz, as in [SPEC.md](SPEC.md) |
| `drift_hz_s` | no | drift, Hz per second |
| `copies` | no | how many bursts were added together: 1, 2 or 4. Default 1 |
| `payload` | yes | the 16 payload bytes as 32 hexadecimal digits |

The payload is sent as received, not translated. The server unpacks it, so new packet types need no new receiver software.
Unknown fields must be ignored.

**Only packets that passed the CRC may be reported.**

## Answer

`200` means the request was understood:

```json
{ "accepted": 1, "rejected": [ { "index": 1, "reason": "time is more than a day old" } ] }
```

`accepted` includes packets the server already had. `index` counts from 0 in the `packets` list.

| Status | What the receiver should do |
|---|---|
| 200 | drop the packets from its queue, including rejected ones: they will not be accepted later |
| 429 or 5xx, or no answer | keep them and try again, waiting longer each time |
| other 4xx | the request itself is wrong: show the message and do not repeat it |

## Rules for receivers

- Send within about a minute of decoding. Collect packets that arrive together into one request, at most 100.
- With nothing to report, send an empty `packets` list every 5 minutes. It says the station is listening.
- Sending the same packet twice is harmless.
- Keep the computer's clock right to within a few seconds.
- The time of a decode should come from the clock, not from counting audio samples since the program started: sound card clocks run off.

## Rules for servers

- Identical payloads within 10 minutes are one packet, however many stations or copies reported it. For each station keep the best SNR.
- Refuse packets more than a day old or more than 2 minutes in the future.
- Receiving callsigns are taken on trust, as on other reporting networks. The payload has a CRC against noise, not a signature
  against forgery.

## Not defined yet

Sharing soft values of bursts that no single station could decode, so that a server can add them. That will be a separate request.
