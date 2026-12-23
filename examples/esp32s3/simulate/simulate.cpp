/* Runs the real main.cpp with a simulated Si5351, and writes what a receiver on the dial frequency would hear.
 * The chip is modelled from its data sheet alone: registers in, frequency out. usage: simulate SECONDS OUT.wav */
#include "Arduino.h"
#include "Wire.h"
#include "../src/config.h"
#include <cstdlib>
#include <random>
#include <vector>
void setup(); void loop();
int64_t now_us = 0;
FakeSerial Serial; FakeWire Wire;
static uint8_t reg[256];
static const int RATE = 12000;
static std::vector<int16_t> sound;
static double phase = 0, seconds, true_reference = 0;
static const char *path;
static int changes = 0, resets = 0, bad = 0;

static double ratio(int r) {
    double p3 = (reg[r + 5] >> 4) << 16 | reg[r] << 8 | reg[r + 1], p1 = (reg[r + 2] & 3) << 16 | reg[r + 3] << 8 | reg[r + 4], p2 = (reg[r + 5] & 15) << 16 | reg[r + 6] << 8 | reg[r + 7];
    return (p1 + p2 / p3 + 512) / 128;
}
static double output() {
    if (reg[3] & 1 || reg[16] & 0x80) return 0;
    double vco = true_reference * ratio(26), div = ratio(42);
    if (vco < 592e6 || vco > 900e6 || div != floor(div) || fmod(div, 2) != 0 || !(reg[16] & 0x40) || (reg[16] & 0x2C) != 0x0C || reg[149] & 0x80) bad++;
    return vco / div;
}
static void finish() {
    FILE *f = fopen(path, "wb"); uint32_t n = (uint32_t)sound.size() * 2, v; uint16_t s;
    auto u32 = [&](uint32_t x) { v = x; fwrite(&v, 4, 1, f); }; auto u16 = [&](uint16_t x) { s = x; fwrite(&s, 2, 1, f); };
    fwrite("RIFF", 4, 1, f); u32(36 + n); fwrite("WAVEfmt ", 8, 1, f); u32(16); u16(1); u16(1); u32(RATE); u32(RATE * 2); u16(2); u16(16); fwrite("data", 4, 1, f); u32(n);
    fwrite(sound.data(), 2, sound.size(), f); fclose(f);
    fprintf(stderr, "%d writes to the chip, %d PLL resets, %d bad settings\n", changes, resets, bad);
    exit(bad != 0);
}
/* sound up to now, with the settings as they have been since the last write */
static void play() {
    static std::mt19937 rng(1); static std::normal_distribution<double> noise(0, 1500);
    double hz = output();
    while (sound.size() < now_us * (double)RATE / 1e6) {
        if (sound.size() >= seconds * RATE) finish();
        double v = 0;
        if (hz > 0) { phase += 2 * M_PI * (hz - DIAL_HZ) / RATE; v = 3000 * sin(phase); }
        v += noise(rng); sound.push_back((int16_t)(v > 32767 ? 32767 : v < -32768 ? -32768 : v));
    }
}
void delay(uint32_t ms) { now_us += ms * 1000LL; play(); }
int FakeWire::endTransmission() {
    now_us += count * 23 + 25;                      /* 9 bits a byte at 400 kHz, and the address */
    play();
    for (int i = 1; i < count; i++) reg[buffer[0] + i - 1] = buffer[i];
    changes++;
    if (buffer[0] == 177 && buffer[1] & 0x20) { resets++; if (output() > 0) bad++; }
    return 0;
}
int main(int argc, char **argv) {
    if (argc < 3) return 2;
    seconds = atof(argv[1]); path = argv[2]; true_reference = argc > 3 ? atof(argv[3]) : REFERENCE_HZ;
    reg[3] = 0; for (int i = 16; i < 24; i++) reg[i] = 0x80;
    setup();
    for (;;) loop();
}
