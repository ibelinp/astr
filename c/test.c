/* Checks the encoder against the Python reference, and the packing and Si5351 helpers. Run: make test */
#include "astr.h"
#include "si5351.h"
#include <math.h>
#include <stdio.h>
#include <string.h>
static uint8_t reg[256];
static double ratio(int r) {
    double p3 = (reg[r + 5] >> 4) << 16 | reg[r] << 8 | reg[r + 1], p1 = (reg[r + 2] & 3) << 16 | reg[r + 3] << 8 | reg[r + 4], p2 = (reg[r + 5] & 15) << 16 | reg[r + 6] << 8 | reg[r + 7];
    return (p1 + p2 / p3 + 512) / 128;
}

/* A chip that uses every byte at once: how far the output is off while a tone is written, and for how long at 400 kHz I2C. */
static double target, slip; static int watch;
static int chip(uint8_t r, const uint8_t *d, uint8_t n) {
    double wrong = 0, end = 0;
    if (watch) { uint8_t old[8]; memcpy(old, reg + r, 8); memcpy(reg + r, d, n); end = target * ratio(26) / ratio(42); memcpy(reg + r, old, 8); }
    double start = watch ? target * ratio(26) / ratio(42) : 0;
    while (n--) {
        reg[r++] = *d++;
        if (watch && n) { double hz = target * ratio(26) / ratio(42), a = fabs(hz - start), b = fabs(hz - end); wrong += (a < b ? a : b) * 22.5e-6 * 360; }
    }
    if (wrong > slip) slip = wrong;
    return 1;
}

int main(int argc, char **argv) {
    char line[300], want[101], got[101]; int n = 0, bad = 0; FILE *f = fopen(argc > 1 ? argv[1] : "../vectors/frames.txt", "r");
    if (!f) { puts("vectors not found"); return 1; }
    while (fgets(line, sizeof line, f)) {
        uint8_t p[16], t[100]; if (line[0] == '#') continue;
        for (int i = 0; i < 16; i++) { unsigned b; sscanf(line + 2 * i, "%2x", &b); p[i] = (uint8_t)b; }
        sscanf(line + 33, "%100s", want); astr_encode(p, t);
        for (int i = 0; i < 100; i++) snprintf(got + i, 2, "%x", t[i]);
        n++; if (strcmp(got, want)) bad++;
    }
    fclose(f); printf("encoder: %d frames, %d wrong\n", n, bad); if (n < 32) bad++;
    const char *ok[] = {"N4IP", "K1JT", "W1AW", "G4WJS", "AA0AAA", "9A1A", "ZZ9ZZZ", "n4ip"}, *no[] = {"", "N4", "NOCALL", "4", "1234", "N4IP/1234567X", "N4 P", "N4I-1"};
    const char *code[] = {"PJ4/N4IP", "N4IP/P", "GB100ABC", "AAA0A", "N4IPXX", "pj4/n4ip", "VP8/G4WJS/MM", "ABC123DEF456"};
    astr_report r; uint8_t p[16], q[16]; astr_init(&r, ASTR_BALLOON, "", 0);
    for (int i = 0; i < 8; i++) { strcpy(r.callsign, ok[i]); if (!astr_pack(&r, p)) { printf("refused %s\n", ok[i]); bad++; } memcpy(r.callsign, no[i], strlen(no[i]) < 13 ? strlen(no[i]) + 1 : 13); if (astr_pack(&r, p)) { printf("accepted '%s'\n", no[i]); bad++; } }
    for (int i = 0; i < 8; i++) {
        strcpy(r.callsign, code[i]); if (!astr_pack(&r, p) || !astr_pack_name(&r, p) || !astr_needs_name(code[i])) { printf("refused %s\n", code[i]); bad++; }
        if (astr_needs_name(ok[i])) { printf("%s needs no code\n", ok[i]); bad++; }
    }
    strcpy(r.callsign, "N4IP");
    astr_reading g[6] = {{ASTR_VOLTAGE, 2147483647}, {ASTR_TEMPERATURE, -2147483647}, {63, 5000}, {0, 9}, {35, 0}, {1, 1}};
    if (!astr_pack_sensor(&r, 31, g, 4, p) || astr_pack_sensor(&r, 31, g, 5, p) || astr_pack_sensor(&r, 32, g, 1, p) || astr_pack_sensor(&r, 0, g, 0, p) || astr_pack_sensor(&r, 0, g, 6, p)) { puts("sensor"); bad++; }
    if (!astr_pack_text(&r, "123456789012345", p) || astr_pack_text(&r, "1234567890123456", p) || astr_pack_text(&r, "", p) || astr_pack_text(&r, "a|b", p)) { puts("text"); bad++; }
    const char *lng = "13 CHARACTERSAND 14 MORE HERE"; char full[106]; memset(full, 'A', 105); full[105] = 0;
    if (astr_pack_long_text(&r, 3, lng, 0, p) != 3 || astr_pack_long_text(&r, 3, lng, 2, p) != 3 || astr_pack_long_text(&r, 3, lng, 3, p) || astr_pack_long_text(&r, 16, lng, 0, p)
        || astr_pack_long_text(&r, 0, full, 0, p) || astr_pack_long_text(&r, 0, full + 1, 7, p) != 8 || astr_pack_long_text(&r, 0, "", 0, p)) { puts("long text"); bad++; }
    if (!astr_pack_message(&r, "", 0, 15, "123456789", p) || !astr_pack_message(&r, "PJ4/N4IP", 15, 0, "A", p) || astr_pack_message(&r, "", 0, 0, "1234567890", p) || astr_pack_message(&r, "NOCALL", 0, 0, "A", p)
        || astr_pack_message(&r, "K1JT", 16, 0, "A", p) || astr_pack_message(&r, "K1JT", 0, 0, "", p)) { puts("message"); bad++; }
    if (!astr_pack_custom(&r, 1023, p, q) || astr_pack_custom(&r, 1024, p, q)) { puts("custom"); bad++; }
    astr_init(&r, ASTR_BALLOON, "ABCDEF1234567", 0); if (r.callsign[0]) { puts("half a callsign"); bad++; }
    /* every type with a position: nothing measured, and values far outside, which must not turn into "not measured" or the other way round */
    for (int type = 0; type < 16; type++) {
        int has = type < 3 || type == ASTR_MOVING || type == ASTR_AIRCRAFT;
        astr_init(&r, (uint8_t)type, "N4IP", 0); if (astr_pack(&r, p) != has || astr_pack_name(&r, q) != has) { printf("type %d\n", type); bad++; }
        if (!has) continue;
        static const int end[] = {128, 125, 123, 0, 0, 0, 0, 0, 119, 0, 0, 128};      /* all ones from bit 84 up to here, then zeros */
        for (int i = 84; i < 128; i++) if ((p[i / 8] >> (7 - i % 8) & 1) != (i < end[type])) { printf("type %d: bit %d of a report with nothing measured\n", type, i); bad++; break; }
        for (int sign = 0; sign < 2; sign++) {
            int32_t v = sign ? INT32_MAX : INT32_MIN + 1; astr_init(&r, (uint8_t)type, "N4IP", 0); r.gps = 3; r.lat_e7 = r.lon_e7 = v;
            r.battery_mv = r.altitude_m = r.speed_m_per_h = r.climb_cms = r.temperature_mc = r.solar_mv = r.wave_cm = r.wave_s = r.power_dbm = v; if (!astr_pack(&r, p)) bad++;
            /* altitude and water temperature come first in the packet: 0 at the low end, one below all ones at the high end */
            int bits = type == ASTR_BALLOON || type == ASTR_AIRCRAFT ? 12 : 10; uint32_t got = 0; for (int i = 84; i < 84 + bits; i++) got = got << 1 | (p[i / 8] >> (7 - i % 8) & 1);
            if (got != (sign ? (1u << bits) - 2 : 0)) { printf("type %d: limit %u\n", type, got); bad++; }
        }
    }
    for (int d = -720; d <= 720; d++) { astr_init(&r, ASTR_AIRCRAFT, "N4IP", 0); r.course_deg = d; astr_pack(&r, p); int v = p[13] >> 1; double e = fmod(v * 360. / 127 - d + 1080, 360); if (v > 126 || (e > 1.5 && e < 358.5)) { printf("course %d is sent as %d\n", d, v); bad++; } }
    uint32_t fr[] = {7040000, 10140000, 14097000, 18106000, 21095000, 24926000, 28125000};
    for (int i = 0; i < 7; i++) {
        astr_si5351 s; if (!astr_si5351_plan(25000000, fr[i], &s)) { bad++; continue; }
        double base = 25e6 * (s.a + (double)s.b / s.c) / s.divider, step = 25e6 * s.b_step / s.c / s.divider, vco = base * s.divider;
        printf("Si5351 %8u Hz: divider %u a %u b %u c %u step %u -> base off %.2f Hz, spacing %.7f Hz\n", fr[i], s.divider, s.a, s.b, s.c, s.b_step, base - fr[i], step);
        if (fabs(base - fr[i]) > 1 || fabs(step - 5) > 1e-4 || vco < 600e6 || vco > 900e6) bad++;
    }
    /* the registers must make the planned frequencies, without a carry going wrong, for crystals that are a little off too */
    for (uint32_t ref = 24998000; ref <= 27002000; ref += 285714) for (unsigned i = 0; i < sizeof fr / sizeof *fr; i++) {
        astr_si5351 s; if (!astr_si5351_plan(ref, fr[i], &s)) { bad++; continue; }
        double first = 0;
        for (uint8_t t = 0; t < 16; t++) {
            if (!(t ? si5351_tone(chip, &s, t) : si5351_prepare(chip, &s, 0))) bad++;
            double hz = ref * ratio(26) / ratio(42); if (!t) first = hz;
            if (fabs(hz - first - 5 * t) > 0.001 || fabs(hz - fr[i]) > 5 * t + 1) bad++;
        }
    }
    /* the phase must not slip while a tone is written, anywhere in the WSPR segments and with any crystal */
    struct { const char *band; uint32_t dial; } bands[] = {{"60 m", 5287200}, {"40 m", 7038600}, {"30 m", 10138700}, {"20 m", 14095600}, {"17 m", 18104600},
        {"15 m", 21094600}, {"12 m", 24924600}, {"10 m", 28124600}, {"6 m", 50293000}};
    for (unsigned i = 0; i < sizeof bands / sizeof *bands; i++) {
        int count = 0, avoid = 0; slip = 0;
        for (uint32_t ref = 24998000; ref <= 27002000; ref += 16700) for (uint32_t f = 305; f <= 2620; f += 13) {
            astr_si5351 s; int good = astr_si5351_plan(ref, bands[i].dial + f, &s); count++; if (!good) { bad++; continue; }
            double vco = (double)ref * (s.a + (double)s.b / s.c), step = (double)ref * s.b_step / s.c / s.divider;
            if (vco < 600e6 || vco > 900e6 + 1000 || fabs(vco / s.divider - bands[i].dial - f) > 1.5 || fabs(step - 5) > 1e-4) bad++;
            if (good == 2) { avoid++; continue; }
            watch = 0; si5351_prepare(chip, &s, 0); watch = 1; target = ref;
            for (uint8_t t = 1; t < 16; t++) si5351_tone(chip, &s, t);
            si5351_tone(chip, &s, 0); si5351_tone(chip, &s, 15); watch = 0;
        }
        printf("Si5351 %s: %d settings, %d to avoid, in the others the phase slips %.1f degrees at most\n", bands[i].band, count, avoid, slip); if (slip > 8 || avoid > count / 100) bad++;
    }
    int lo = 0, hi = 0;
    for (uint32_t i = 0; i < 100000; i++) { int o = astr_pick_offset_hz(i); if (o < 305 || o > 2620 || (o > 1320 && o < 1630)) bad++; if (o < 1400) lo++; else hi++; }
    printf("offsets: %d below WSPR, %d above\n", lo, hi); if (lo < 45000 || hi < 45000) bad++;
    puts(bad ? "FAILED" : "all good"); return bad != 0;
}
