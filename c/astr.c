/* ASTR node library. MIT license. */
#include "astr.h"
#include "astr_tables.h"

static uint8_t gf_mul(uint8_t a, uint8_t b) {
    uint8_t r = 0;
    while (b) {
        if (b & 1) r ^= a;
        a = (uint8_t)((a << 1) ^ ((a & 0x80) ? 0x1d : 0));
        b >>= 1;
    }
    return r;
}

static uint32_t crc24(const uint8_t *p, int n) {
    uint32_t r = 0xB704CE;
    while (n--) {
        r ^= (uint32_t)*p++ << 16;
        for (int i = 0; i < 8; i++) r = (r << 1) ^ ((r & 0x800000) ? 0x1864CFB : 0);
    }
    return r & 0xFFFFFF;
}

void astr_encode(const uint8_t payload[ASTR_PAYLOAD], uint8_t tones[ASTR_TONES]) {
    uint8_t info[19], word[38];
    /* mixed with a fixed pattern, so that a payload full of zeros does not become one long tone */
    for (int i = 0; i < 16; i++) info[i] = payload[i] ^ ASTR_WHITE[i];
    uint32_t crc = crc24(info, ASTR_PAYLOAD);
    info[16] = (uint8_t)(crc >> 16); info[17] = (uint8_t)(crc >> 8); info[18] = (uint8_t)crc;
    for (int i = 0; i < 19; i++) word[ASTR_INFO_POS[i]] = info[i];
    for (int r = 0; r < 19; r++) {
        uint8_t s = 0;
        for (int i = 0; i < 19; i++) s ^= gf_mul(ASTR_G[19 * r + i], info[i]);
        word[ASTR_PARITY_POS[r]] = s;
    }
    /* sync blocks of 8 at 0, 46 and 92; data in between */
    int d = 0, s = 0;
    for (int i = 0; i < ASTR_TONES; i++) {
        if (i < 8 || (i >= 46 && i < 54) || i >= 92) tones[i] = ASTR_SYNC_TONE[s++];
        else { tones[i] = (d & 1) ? (word[d >> 1] & 15) : (word[d >> 1] >> 4); d++; }
    }
}

static int call_digit(char c) { return c >= '0' && c <= '9'; }
static int call_letter(char c) { return c >= 'A' && c <= 'Z'; }

#define STANDARD_CALLS 262177560u

/* Six places: [blank 0-9 A-Z][0-9 A-Z][0-9][blank A-Z] x3. The digit always lands in the third place. */
static int standard_call(const char *s, int n, uint32_t *out) {
    char c[6] = {' ', ' ', ' ', ' ', ' ', ' '};
    int off;
    if (n < 3 || n > 6) return 0;
    if (call_digit(s[2])) off = 0; else if (call_digit(s[1])) off = 1; else return 0;
    if (n + off > 6) return 0;
    for (int i = 0; i < n; i++) c[i + off] = s[i];
    for (int i = 0; i < 6; i++) {
        int dig = call_digit(c[i]), let = call_letter(c[i]), sp = c[i] == ' ';
        if (i == 0 ? !(dig || let || sp) : i == 1 ? !(dig || let) : i == 2 ? !dig : !(let || sp)) return 0;
        if (i > 3 && let && c[i - 1] == ' ') return 0;
    }
    uint32_t v = c[0] == ' ' ? 0 : call_digit(c[0]) ? (uint32_t)(c[0] - '0' + 1) : (uint32_t)(c[0] - 'A' + 11);
    v = v * 36 + (call_digit(c[1]) ? (uint32_t)(c[1] - '0') : (uint32_t)(c[1] - 'A' + 10));
    v = v * 10 + (uint32_t)(c[2] - '0');
    for (int i = 3; i < 6; i++) v = v * 27 + (c[i] == ' ' ? 0 : (uint32_t)(c[i] - 'A' + 1));
    *out = v;
    return 1;
}

static void put(uint8_t *p, int *pos, uint32_t v, int bits) {
    while (bits--) { if ((v >> bits) & 1) p[*pos >> 3] |= (uint8_t)(0x80 >> (*pos & 7)); (*pos)++; }
}
/* round((v - lo) / step), limited to 0..max */
static uint32_t scale(int32_t v, int32_t lo, int32_t step, uint32_t max) {
    if (v <= lo) return 0;
    uint32_t q = ((uint32_t)v - (uint32_t)lo + (uint32_t)step / 2) / (uint32_t)step;
    return q > max ? max : q;
}

/* The same, with the highest number of the field for "not measured". */
static uint32_t field(int32_t v, int32_t lo, int32_t step, int bits) { uint32_t none = (1u << bits) - 1; return v == ASTR_NONE ? none : scale(v, lo, step, none - 1); }
/* One of a list. A number that does not fit is not said. */
static uint32_t choice(int32_t v, int bits) { uint32_t none = (1u << bits) - 1; return v < 0 || v >= (int32_t)none ? none : (uint32_t)v; }
/* The circle in one step less than the field has numbers. */
static uint32_t course(int32_t deg, int bits) { int32_t n = (1 << bits) - 1; return deg == ASTR_NONE ? (uint32_t)n : (uint32_t)(((deg % 360 + 360) % 360 * n + 180) / 360 % n); }

/* Capitals, 3 to 12 characters of A-Z 0-9 and /, with at least one letter and one digit. Returns the length, 0 if it is no callsign. */
static int clean_call(const char *in, char s[13]) {
    int n = 0, digits = 0, letters = 0;
    for (; in[n]; n++) {
        char k = in[n];
        if (n == 12) return 0;
        if (k >= 'a' && k <= 'z') k = (char)(k - 32);
        if (call_digit(k)) digits++; else if (call_letter(k)) letters++; else if (k != '/') return 0;
        s[n] = k;
    }
    s[n] = 0;
    return n >= 3 && digits && letters ? n : 0;
}

/* The 28-bit number: the callsign itself, or above STANDARD_CALLS a code made from it. */
static int pack_call(const char *in, uint32_t *out) {
    char s[13]; int n = clean_call(in, s);
    if (!n) return 0;
    if (!standard_call(s, n, out)) *out = STANDARD_CALLS + (crc24((const uint8_t *)s, n) & 0x3FFFFF);
    return 1;
}

int astr_needs_name(const char *callsign) { uint32_t v; return pack_call(callsign, &v) && v >= STANDARD_CALLS; }

/* The part every packet starts with. Returns the next free bit, 0 if the callsign cannot be sent. */
static int head(const astr_report *r, int type, uint8_t *p) {
    uint32_t call; int n = 0;
    if (!pack_call(r->callsign, &call)) return 0;
    for (int i = 0; i < ASTR_PAYLOAD; i++) p[i] = 0;
    put(p, &n, r->uplink & 1, 1); put(p, &n, r->rx_window & 1, 1); put(p, &n, (uint32_t)type, 4);
    put(p, &n, call, 28); put(p, &n, r->node & 15, 4);
    return n;
}

static int has_position(int type) { return type <= ASTR_BEACON || type == ASTR_MOVING || type == ASTR_AIRCRAFT; }

void astr_init(astr_report *r, uint8_t type, const char *callsign, uint8_t node) {
    int i = 0;
    r->uplink = r->rx_window = 0; r->type = type; r->node = node;
    for (; i < 12 && callsign[i]; i++) r->callsign[i] = callsign[i];
    if (callsign[i]) i = 0;                    /* too long: none, so that nothing is sent under half a callsign */
    r->callsign[i] = 0;
    r->lat_e7 = r->lon_e7 = 0; r->gps = r->group = 0;
    r->battery_mv = r->altitude_m = r->speed_m_per_h = r->course_deg = r->climb_cms = r->temperature_mc = r->solar_mv = ASTR_NONE;
    r->wave_cm = r->wave_s = r->power_dbm = r->antenna = r->what = ASTR_NONE;
}

int astr_pack(const astr_report *r, uint8_t p[ASTR_PAYLOAD]) {
    int n = has_position(r->type) ? head(r, r->type, p) : 0;
    if (!n) return 0;
    /* these 46 bits are the same in every type with a position */
    int64_t lat = (int64_t)r->lat_e7 + 900000000, lon = (int64_t)r->lon_e7 + 1800000000;
    if (lat < 0) lat = 0;
    if (lon < 0) lon = 0;
    lat = (lat << 20) / 1800000000; lon = (lon << 21) / 3600000000LL;
    if (lat > 0xFFFFF) lat = 0xFFFFF;
    if (lon > 0x1FFFFF) lon = 0x1FFFFF;
    put(p, &n, (uint32_t)lat, 20); put(p, &n, (uint32_t)lon, 21); put(p, &n, r->gps & 3, 2); put(p, &n, r->group & 7, 3);
    switch (r->type) {
    case ASTR_BALLOON:
        put(p, &n, field(r->altitude_m, 0, 10, 12), 12); put(p, &n, field(r->speed_m_per_h, 0, 4000, 7), 7); put(p, &n, field(r->climb_cms, -800, 50, 5), 5);
        put(p, &n, field(r->temperature_mc, -90000, 1000, 7), 7); put(p, &n, field(r->battery_mv, 2000, 25, 7), 7); put(p, &n, field(r->solar_mv, 0, 100, 6), 6);
        break;
    case ASTR_BUOY:
        put(p, &n, field(r->temperature_mc, -5000, 50, 10), 10); put(p, &n, field(r->wave_cm, 0, 10, 8), 8); put(p, &n, field(r->wave_s, 0, 1, 5), 5);
        put(p, &n, field(r->speed_m_per_h, 0, 100, 6), 6); put(p, &n, course(r->course_deg, 6), 6); put(p, &n, field(r->battery_mv, 2000, 50, 6), 6);
        break;
    case ASTR_BEACON:
        put(p, &n, field(r->altitude_m, 0, 5, 10), 10); put(p, &n, choice(r->what, 5), 5); put(p, &n, field(r->power_dbm, -10, 1, 6), 6); put(p, &n, choice(r->antenna, 4), 4);
        put(p, &n, field(r->temperature_mc, -90000, 1000, 7), 7); put(p, &n, field(r->battery_mv, 2000, 25, 7), 7);
        break;
    case ASTR_MOVING:
        put(p, &n, field(r->altitude_m, 0, 5, 10), 10); put(p, &n, field(r->speed_m_per_h, 0, 1000, 8), 8); put(p, &n, course(r->course_deg, 6), 6);
        put(p, &n, choice(r->what, 5), 5); put(p, &n, field(r->battery_mv, 2000, 50, 6), 6);
        break;
    default:                                   /* aircraft */
        put(p, &n, field(r->altitude_m, 0, 10, 12), 12); put(p, &n, field(r->speed_m_per_h, 0, 4000, 8), 8); put(p, &n, course(r->course_deg, 7), 7);
        put(p, &n, field(r->climb_cms, -3150, 50, 7), 7); put(p, &n, choice(r->what, 4), 4); put(p, &n, field(r->battery_mv, 2000, 50, 6), 6);
    }
    return 1;
}

int astr_pack_name(const astr_report *r, uint8_t p[ASTR_PAYLOAD]) {
    char s[13]; int n = head(r, ASTR_NAME, p), len;
    if (!n || !has_position(r->type)) return 0;
    len = clean_call(r->callsign, s);
    uint64_t v = 0;                            /* 12 places of 38 values fit in 63 bits */
    for (int i = 0; i < 12; i++) v = v * 38 + (i >= len ? 0 : s[i] == '/' ? 37 : call_digit(s[i]) ? (uint32_t)(s[i] - '0' + 1) : (uint32_t)(s[i] - 'A' + 11));
    put(p, &n, (uint32_t)(v >> 32), 31); put(p, &n, (uint32_t)v, 32); put(p, &n, r->type, 4);
    return 1;
}

/* What 0 stands for and the size of a step, both in thousandths of the unit. SPEC.md has the names and units. */
static const struct { int32_t lo, step; } QUANTITY[] = {
    {0, 0}, {0, 10}, {0, 100}, {-1024, 1}, {-102400, 100}, {0, 100}, {0, 1}, {-100000, 100}, {-273000, 1000}, {0, 100}, {0, 600}, {900000, 100},
    {0, 100}, {0, 200}, {0, 100}, {0, 1000}, {0, 100000}, {0, 10}, {-10240, 10}, {0, 1000}, {0, 5000}, {0, 500}, {0, 10}, {-102400, 100},
    {-10240, 10}, {-204800, 200}, {0, 1000}, {0, 1000}, {0, 1000}, {-180000, 100}, {0, 100}, {0, 10}, {0, 50}, {-10240, 10}, {0, 1000} };

int astr_pack_sensor(const astr_report *r, uint8_t page, const astr_reading *list, int count, uint8_t p[ASTR_PAYLOAD]) {
    int n = head(r, ASTR_SENSOR, p);
    if (!n || page > 31 || count < 1 || count > 5) return 0;
    put(p, &n, page, 5);
    for (int i = 0; i < count; i++) {
        uint8_t q = list[i].quantity; int32_t lo = 0, step = 1000;
        if (q > 63 || (q > ASTR_COUNT && q < ASTR_NUMBER_A)) return 0;
        if (q && q <= ASTR_COUNT) { lo = QUANTITY[q].lo; step = QUANTITY[q].step; }
        put(p, &n, q, 6); put(p, &n, q ? scale(list[i].milli, lo, step, 2047) : 0, 11);
    }
    return 1;
}

/* `count` characters of 6 bits, filled up with spaces. Moves `text` on. Returns 0 if one cannot be sent. */
static int letters(uint8_t *p, int *n, const char **text, int count) {
    while (count--) {
        char k = **text ? *(*text)++ : ' ';
        if (k >= 'a' && k <= 'z') k = (char)(k - 32);
        if (k < 32 || k > 95) return 0;
        put(p, n, (uint32_t)(k - 32), 6);
    }
    return 1;
}

int astr_pack_text(const astr_report *r, const char *text, uint8_t p[ASTR_PAYLOAD]) {
    int n = head(r, ASTR_TEXT, p);
    return n && text[0] && letters(p, &n, &text, 15) && !*text;
}

int astr_pack_long_text(const astr_report *r, uint8_t number, const char *text, uint8_t part, uint8_t p[ASTR_PAYLOAD]) {
    int n = head(r, ASTR_LONG_TEXT, p), len = 0, parts;
    while (len <= 104 && text[len]) len++;
    parts = (len + 12) / 13;
    if (!n || !len || len > 104 || part >= parts || number > 15) return 0;
    put(p, &n, part, 3); put(p, &n, (uint32_t)parts - 1, 3); put(p, &n, number, 4);
    text += 13 * part;
    return letters(p, &n, &text, 13) ? parts : 0;
}

int astr_pack_message(const astr_report *r, const char *to, uint8_t to_node, uint8_t number, const char *text, uint8_t p[ASTR_PAYLOAD]) {
    int n = head(r, ASTR_MESSAGE, p); uint32_t call = 0;
    if (!n || !text[0] || number > 15 || to_node > 15 || (to[0] && !pack_call(to, &call))) return 0;
    put(p, &n, call, 28); put(p, &n, to[0] ? to_node : 0, 4); put(p, &n, number, 4);
    return letters(p, &n, &text, 9) && !*text;
}

int astr_pack_custom(const astr_report *r, uint16_t format, const uint8_t bits[10], uint8_t p[ASTR_PAYLOAD]) {
    int n = head(r, ASTR_CUSTOM, p);
    if (!n || format > 1023) return 0;
    put(p, &n, format, 10);
    for (int i = 0; i < 10; i++) put(p, &n, bits[i], 8);
    return 1;
}

uint16_t astr_pick_offset_hz(uint32_t x) {
    /* a burst covers tone 0 - 5 Hz to tone 0 + 80 Hz: 305..1320 below WSPR, 1630..2620 above, clear of WSPR15 up to 1625 */
    x = (x ^ (x >> 16)) * 0x45d9f3bu; x ^= x >> 16;
    x %= 2007;
    return (uint16_t)(x < 1016 ? 305 + x : 1630 + (x - 1016));
}

static int plan(uint32_t ref, uint32_t base, uint32_t div, astr_si5351 *o) {
    /* 5 Hz = ref / (c * div) * b_step: take the largest b_step whose c fits in 20 bits */
    uint64_t den = (uint64_t)div * 5; uint32_t best = 0;
    for (uint32_t n = 1; n < 500; n++) { uint64_t c = ((uint64_t)ref * n + den / 2) / den; if (c > 1048575) break; best = n; }
    if (!best) return 0;
    o->divider = div; o->b_step = best; o->c = (uint32_t)(((uint64_t)ref * best + den / 2) / den);
    uint64_t vco = (uint64_t)base * div;
    o->a = (uint32_t)(vco / ref); o->b = (uint32_t)(((vco % ref) * o->c + ref / 2) / ref);
    if (o->b >= o->c) { o->b -= o->c; o->a++; }
    return 1;
}
/* The chip gets a new tone byte by byte. If it uses a half-written one, a change in P1 puts the output far off for a moment: usually the phase
 * slips some 15 to 60 degrees, but whole turns if a higher byte of P1 changes too. A change in the top 4 bits of P2 does 1/16 of that.
 * 0: neither changes from tone 0 to 15. 1: only P2. 2: P1. */
static int carries(const astr_si5351 *o) {
    uint32_t last = o->b + 15 * o->b_step, p = 128 * o->b / o->c, q = 128 * last / o->c;
    if (p != q) return 2;
    return (128 * o->b - o->c * p) >> 16 != (128 * last - o->c * q) >> 16;
}
int astr_si5351_plan(uint32_t ref, uint32_t base, astr_si5351 *o) {
    if (base < 4700000u || base > 112000000u || !ref) return 0;
    uint32_t div = (900000000u / base) & ~1u; int best = 3;
    if (div > 126) div = 126;                  /* PLL then runs at 592 MHz or more; the chip wants 600 to 900 */
    if (div < 8) return 0;
    /* the carries fall on other frequencies with another divider, so take the first one without */
    for (uint32_t d = div; best && d >= 8 && (d == div || (uint64_t)base * d >= 600000000u); d -= 2) {
        astr_si5351 s; int n;
        if (plan(ref, base, d, &s) && (n = carries(&s)) < best) { best = n; *o = s; }
    }
    return best == 3 ? 0 : best == 2 ? 2 : 1;
}
