/* astr-tx: makes a WAV file (or a tone list) from telemetry. For the bench, or to play into an SSB transmitter. */
#include "astr.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void le(FILE *f, uint32_t v, int n) { while (n--) { fputc((int)(v & 255), f); v >>= 8; } }
static void usage(void) {
    fputs("astr-tx -c CALLSIGN[-node] [-n node] [-T balloon, buoy, beacon, moving or aircraft; or its number] [-p lat,lon or grid] [-g group 0-7]\n"
          "           [-a altitude m] [-s speed km/h] [-C course degrees] [-v climb m/s] [-t temperature C, of the water for a buoy] [-b battery V]\n"
          "           [-l solar V] [-w wave height m] [-W wave period s] [-d power dBm] [-A antenna] [-i what it is, such as car, glider or mountain]\n"
          "           What is left out is sent as not measured. Each type sends only what it has room for, see SPEC.md\n"
          "  or, instead of position and telemetry, one of\n"
          "           -N 1                                 the callsign in full, needed for one such as PJ4/N4IP\n"
          "           -q voltage=12.34,humidity=45 [-P page 0-31]     up to 5 sensor readings; - leaves a place empty\n"
          "           -m \"UP TO 15 SIGNS\"                  text\n"
          "           -m \"UP TO 9\" -M CALLSIGN[-node] [-k number 0-15]     to one station, or to everybody with -M ALL\n"
          "           -L \"UP TO 104 SIGNS\" -K part [-k number 0-15]       one part of a long text, counted from 1\n"
          "           -X 20 hex digits [-F format 0-1023]                 80 bits of your own\n"
          "           -x 32 hex digits                     a whole payload\n"
          "  and how to send it:\n"
          "           [-r repeats 1,2,4] [-f audio Hz, default 1500] [-R sample rate, default 12000] [-S lead-in s, default 1]\n"
          "           [-o file.wav]      without -o it prints the payload and the tones\n", stderr);
    exit(2);
}
static const char *const TYPES[] = {"balloon", "buoy", "beacon", 0, 0, 0, 0, 0, "moving", 0, 0, "aircraft"};
static const char *const PLACES[] = {"home", "mountain", "repeater", "weather", "lighthouse", "school", "club", "test"};
static const char *const MOVERS[] = {"walker", "bicycle", "motorcycle", "car", "truck", "boat", "ship", "train", "animal"};
static const char *const FLYERS[] = {"airplane", "glider", "helicopter", "drone", "airship", "paraglider", "ultralight"};
static const char *const ANTENNAS[] = {"wire", "dipole", "vertical", "loop", "beam", "whip"};
#define LIST(l) l, (int)(sizeof l / sizeof *l)
/* A name from a list, or its number. */
static int pick(const char *v, const char *const *list, int count) {
    char *end; long k = strtol(v, &end, 10);
    if (end != v && !*end && k >= 0 && k < 100) return (int)k;
    for (int i = 0; i < count; i++) if (list[i] && !strcmp(v, list[i])) return i;
    usage(); return 0;
}
static int32_t milli(const char *v) { return (int32_t)lround(atof(v) * 1000); }
/* "N4IP-4" to callsign and node */
static void who(const char *v, char call[13], uint8_t *node) {
    const char *dash = strchr(v, '-'); size_t len = dash ? (size_t)(dash - v) : strlen(v); char *end;
    if (len > 12) usage();
    memcpy(call, v, len); call[len] = 0;
    if (dash) { long k = strtol(dash + 1, &end, 10); if (*end || end == dash + 1 || k < 0 || k > 15) usage(); *node = (uint8_t)k; }
}
static const char *const NAMES[] = {"-", "voltage", "high_voltage", "current", "high_current", "power", "small_power", "temperature", "wide_temperature", "humidity",
    "pressure", "ground_pressure", "wind", "direction", "rain", "sunlight", "brightness", "uv", "level", "distance", "co2", "dust", "radiation", "magnetic",
    "acceleration", "angle", "satellites", "seconds", "hours", "signal", "percent", "ph", "salinity", "frequency_error", "count"};

/* "voltage=12.34,number_a=7" to readings. Returns how many, 0 if something is wrong. */
static int readings(const char *v, astr_reading *out) {
    char s[300]; int n = 0;
    if (strlen(v) >= sizeof s) return 0;
    strcpy(s, v);
    for (char *item = strtok(s, ","); item; item = strtok(0, ",")) {
        char *eq = strchr(item, '='); int q = -1;
        if (n == 5) return 0;
        if (eq) *eq = 0;
        for (int i = 0; i <= ASTR_COUNT; i++) if (!strcmp(item, NAMES[i])) q = i;
        if (!strncmp(item, "number_", 7) && item[7] >= 'a' && item[7] <= 'h' && !item[8]) q = ASTR_NUMBER_A + item[7] - 'a';
        if (q < 0 || (q > 0) != (eq != 0)) return 0;
        out[n].quantity = (uint8_t)q; out[n++].milli = eq ? (int32_t)lround(atof(eq + 1) * 1000) : 0;
    }
    return n;
}

/* Middle of a Maidenhead square of 4, 6 or 8 characters. 0 if it is not one. */
static int locator(const char *s, double *lat, double *lon) {
    static const int count[4] = {18, 10, 24, 10}; size_t n = strlen(s); double at[2] = {-180, -90}, size[2] = {360, 180};
    if (n != 4 && n != 6 && n != 8) return 0;
    for (size_t i = 0; i < n; i++) {
        int k = s[i] >= 'a' && s[i] <= 'z' ? s[i] - 32 : s[i], d = k - (i / 2 % 2 ? '0' : 'A');
        if (d < 0 || d >= count[i / 2]) return 0;
        size[i % 2] /= count[i / 2]; at[i % 2] += d * size[i % 2];
    }
    *lon = at[0] + size[0] / 2; *lat = at[1] + size[1] / 2;
    return 1;
}

int main(int argc, char **argv) {
    astr_report r; uint8_t p[16], t[100]; const char *out = 0, *hex = 0, *text = 0, *sensor = 0, *custom = 0, *lng = 0, *what = 0; int name = 0, page = 0, format = 0, part = 1, number = 0, ok;
    char to[13] = ""; uint8_t to_node = 0; int message = 0;
    int rep = 1, fs = 12000; double f = 1500, lead = 1, la, lo;
    astr_init(&r, ASTR_BALLOON, "", 0);
    for (int i = 1; i < argc; i += 2) {
        if (argv[i][0] != '-' || i + 1 >= argc || argv[i][1] == 0 || argv[i][2] != 0) usage();
        const char *v = argv[i + 1];
        switch (argv[i][1]) {
        case 'c': who(v, r.callsign, &r.node); break;
        case 'n': r.node = (uint8_t)atoi(v); break;
        case 'p': if ((!locator(v, &la, &lo) && sscanf(v, "%lf,%lf", &la, &lo) != 2) || fabs(la) > 90 || fabs(lo) > 180) usage(); r.lat_e7 = (int32_t)lround(la * 1e7); r.lon_e7 = (int32_t)lround(lo * 1e7); r.gps = 3; break;
        case 'a': r.altitude_m = atoi(v); break;
        case 's': r.speed_m_per_h = milli(v); break;
        case 'C': r.course_deg = (int32_t)lround(atof(v)); break;
        case 'v': r.climb_cms = (int32_t)lround(atof(v) * 100); break;
        case 't': r.temperature_mc = milli(v); break;
        case 'b': r.battery_mv = milli(v); break;
        case 'l': r.solar_mv = milli(v); break;
        case 'w': r.wave_cm = (int32_t)lround(atof(v) * 100); break;
        case 'W': r.wave_s = (int32_t)lround(atof(v)); break;
        case 'd': r.power_dbm = (int32_t)lround(atof(v)); break;
        case 'A': r.antenna = pick(v, LIST(ANTENNAS)); break;
        case 'i': what = v; break;
        case 'g': r.group = (uint8_t)atoi(v); break;
        case 'T': r.type = (uint8_t)pick(v, LIST(TYPES)); break;
        case 'x': hex = v; break;
        case 'N': name = atoi(v); break;
        case 'q': sensor = v; break;
        case 'P': page = atoi(v); break;
        case 'm': text = v; break;
        case 'M': message = 1; if (strcmp(v, "ALL")) who(v, to, &to_node); break;
        case 'L': lng = v; break;
        case 'K': part = atoi(v); break;
        case 'k': number = atoi(v); break;
        case 'F': format = atoi(v); break;
        case 'X': custom = v; break;
        case 'r': rep = atoi(v); break;
        case 'f': f = atof(v); break;
        case 'R': fs = atoi(v); break;
        case 'S': lead = atof(v); break;
        case 'o': out = v; break;
        default: usage();
        }
    }
    if (rep < 1 || rep > 16 || fs < 6000 || fs % 5 || lead < 0 || lead > 3600 || f < 0 || f + 80 > fs / 2) usage();
    if (part < 1 || part > 8 || number < 0 || number > 15 || format < 0 || format > 1023) usage();
    if (what) r.what = r.type == ASTR_MOVING ? pick(what, LIST(MOVERS)) : r.type == ASTR_AIRCRAFT ? pick(what, LIST(FLYERS)) : pick(what, LIST(PLACES));
    if (hex) {
        if (strlen(hex) != 32) usage();
        for (int i = 0; i < 16; i++) { unsigned b; if (sscanf(hex + 2 * i, "%2x", &b) != 1) usage(); p[i] = (uint8_t)b; }
    } else {
        astr_reading list[5]; uint8_t b[10] = {0}; int n;
        if (name) ok = astr_pack_name(&r, p);
        else if (sensor) { n = readings(sensor, list); ok = n && page >= 0 && page < 32 && astr_pack_sensor(&r, (uint8_t)page, list, n, p); }
        else if (message) ok = text && astr_pack_message(&r, to, to_node, (uint8_t)number, text, p);
        else if (text) ok = astr_pack_text(&r, text, p);
        else if (lng) ok = astr_pack_long_text(&r, (uint8_t)number, lng, (uint8_t)(part - 1), p);
        else if (custom) {
            ok = strlen(custom) == 20 && strspn(custom, "0123456789abcdefABCDEF") == 20;
            for (int i = 0; ok && i < 10; i++) { unsigned v; sscanf(custom + 2 * i, "%2x", &v); b[i] = (uint8_t)v; }
            ok = ok && astr_pack_custom(&r, (uint16_t)format, b, p);
        } else ok = astr_pack(&r, p);
        if (!ok) { fputs("astr-tx: this cannot be sent. Check the callsign (3 to 12 of A-Z 0-9 /) and the content\n", stderr); return 2; }
        if (!name && astr_needs_name(r.callsign)) fputs("astr-tx: this callsign goes out as a code. Send it in full as well, with -N 1\n", stderr);
    }
    astr_encode(p, t);
    if (!out) {
        for (int i = 0; i < 16; i++) printf("%02x", p[i]);
        putchar(' ');
        for (int i = 0; i < 100; i++) printf("%x", t[i]);
        putchar('\n');
        return 0;
    }
    FILE *w = fopen(out, "wb");
    if (!w) { perror(out); return 1; }
    uint32_t sym = (uint32_t)fs / 5, edge = (uint32_t)fs / 100, silent = (uint32_t)(lead * fs), on = sym * 100 * (uint32_t)rep, n = on + 2 * silent;
    fwrite("RIFF", 1, 4, w); le(w, 36 + 2 * n, 4); fwrite("WAVEfmt ", 1, 8, w); le(w, 16, 4); le(w, 1, 2); le(w, 1, 2);
    le(w, (uint32_t)fs, 4); le(w, (uint32_t)fs * 2, 4); le(w, 2, 2); le(w, 16, 2); fwrite("data", 1, 4, w); le(w, 2 * n, 4);
    double ph = 0;
    for (uint32_t i = 0; i < n; i++) {
        int v = 0;
        if (i >= silent && i < silent + on) {
            uint32_t k = i - silent, m = k < on - 1 - k ? k : on - 1 - k;
            double g = m < edge ? 0.5 - 0.5 * cos(3.14159265358979 * m / edge) : 1;    /* soft start and end, 10 ms */
            v = (int)lround(16000 * g * sin(ph));
            ph = fmod(ph + 6.283185307179586 * (f + 5.0 * t[(k / sym) % 100]) / fs, 6.283185307179586);
        }
        le(w, (uint32_t)v & 0xFFFF, 2);
    }
    if (fclose(w)) { perror(out); return 1; }
    return 0;
}
