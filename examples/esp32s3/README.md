# A beacon with an ESP32-S3 and an Si5351

This sends your callsign, position, temperature and battery voltage every 10 minutes. It needs an ESP32-S3 board and
an Si5351A module.

**It has not run on real hardware yet, and it has not been compiled for the ESP32.** The program has been run on a computer with a simulated Si5351, and the
ASTR receiver decoded what that chip would have sent. If you try it on a board, please tell us how it went.

## Wiring

| Si5351 module | ESP32-S3 |
|---|---|
| VIN | 3V3 |
| GND | GND |
| SDA | GPIO 8 |
| SCL | GPIO 9 |

The signal comes out of CLK0. It is a square wave of roughly 10 mW, full of harmonics. **Put a low-pass filter for your band
between CLK0 and any antenna.** For the first tests you need no antenna: a receiver close by will hear it.

## Set it up

1. Open `src/config.h`. Put in your callsign, your position and the WSPR dial frequency of your band, such as 14095600 for 20 m. Nothing is sent until
   the callsign and the frequency are there.
2. Build and load it with PlatformIO: `pio run -t upload` in this folder. Then `pio device monitor` shows what it does.
3. Set the frequency right. Put `TEST_CARRIER` at 1 and measure the steady carrier, which should be 1500 Hz above the dial frequency.
   Then `REFERENCE_HZ` becomes its old value times the measured frequency divided by the wanted one. Put `TEST_CARRIER` back at 0.

You are responsible for what you send. Check what your license says about beacons and unattended transmissions.

## Good to know

- The frequency must not drift quickly. Keep the Si5351 out of moving air and away from parts that warm up. A module with a TCXO is better.
- Do not turn on Wi-Fi during a transmission: it warms the board and can disturb the timing.
- If the processor crashes in the middle of a burst, the Si5351 keeps sending a carrier until the program starts again. Think of that before you leave it alone.
- For several copies in a row, set `REPEATS` to 2 or 4.

## Another processor

An ESP32 is easy to get but uses a lot of power. For a balloon, something like an nRF52 or an STM32U0 fits better, and a
Raspberry Pi Pico works in between.

The parts that know about ASTR and the Si5351 are plain C, in the `c` folder. Take `astr.c`, `astr.h`, `astr_tables.h`, `si5351.c` and `si5351.h`
as they are. From your processor you only need:

- a function that writes a few bytes over I2C
- a timer that gives 200 ms steps, counted from the start of the burst
- a random number for the frequency

`send()` in `src/main.cpp` shows how they go together. Each tone is one short I2C write, so the processor can sleep nearly all of the time in between.

## Check it without hardware

    simulate/run.sh RECEIVER

RECEIVER is the path of `astr-rx`. This runs the real `main.cpp` with several settings, works out the frequency from what it writes to the chip,
and checks that the receiver decodes the right text. It takes a few seconds.
