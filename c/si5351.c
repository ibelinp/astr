/* Register numbers and formulas are from Skyworks AN619. */
#include "si5351.h"

enum { OUTPUT_OFF = 3, CLOCK0 = 16, PLL_A = 26, DIVIDER0 = 42, SPREAD = 149, PLL_RESET = 177, CRYSTAL = 183 };

/* The 8 registers of a ratio a + b/c, the same for a PLL and for an output divider. */
static int ratio(si5351_write w, uint8_t reg, uint32_t a, uint32_t b, uint32_t c) {
    uint32_t part = 128 * b / c, p1 = 128 * a + part - 512, p2 = 128 * b - c * part;
    uint8_t r[8] = {(uint8_t)(c >> 8), (uint8_t)c, (uint8_t)(p1 >> 16 & 3), (uint8_t)(p1 >> 8), (uint8_t)p1,
                    (uint8_t)((c >> 16 & 15) << 4 | (p2 >> 16 & 15)), (uint8_t)(p2 >> 8), (uint8_t)p2};
    return w(reg, r, 8);
}
static int one(si5351_write w, uint8_t reg, uint8_t value) { return w(reg, &value, 1); }

int si5351_off(si5351_write w) {
    static const uint8_t down[8] = {0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80};
    int ok = one(w, OUTPUT_OFF, 0xFF);
    return w(CLOCK0, down, 8) && ok;                /* try both, whatever happens */
}
int si5351_tone(si5351_write w, const astr_si5351 *p, uint8_t tone) {
    uint32_t a = p->a, b = p->b + p->b_step * tone;
    while (b >= p->c) { b -= p->c; a++; }
    return ratio(w, PLL_A, a, b, p->c);
}
int si5351_prepare(si5351_write w, const astr_si5351 *p, uint8_t first) {
    return si5351_off(w) && one(w, SPREAD, 0) && one(w, CRYSTAL, 0xD2)          /* 10 pF, as on the usual modules */
        && si5351_tone(w, p, first) && ratio(w, DIVIDER0, p->divider, 0, 1)
        && one(w, CLOCK0, 0x4F)                     /* on, whole-number divider, PLL A, 8 mA */
        && one(w, PLL_RESET, 0x20);                 /* only here: between tones it would make the phase jump */
}
int si5351_output_on(si5351_write w) { return one(w, OUTPUT_OFF, 0xFE); }
