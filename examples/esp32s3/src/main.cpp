/* ASTR beacon: an ESP32-S3 and an Si5351A. Settings are in config.h, wiring is in README.md. */
#include <Arduino.h>
#include <Wire.h>
#include <esp_mac.h>
#include <esp_random.h>
#include <esp_timer.h>
#include "config.h"
#include "astr.h"
#include "si5351.h"

static int write_chip(uint8_t reg, const uint8_t *data, uint8_t count) {
    Wire.beginTransmission(SI5351_ADDRESS);
    Wire.write(reg);
    Wire.write(data, count);
    return Wire.endTransmission() == 0;
}

static void wait_until(int64_t us) {
    int64_t left = us - esp_timer_get_time();
    if (left > 3000) delay((uint32_t)(left / 1000 - 2));        /* sleep for most of it */
    while (esp_timer_get_time() < us) {}                        /* and be exact at the end */
}

/* A number that differs between boards, even if they start at the same moment. */
static uint32_t random_number() {
    uint8_t mac[6] = {0};
    esp_efuse_mac_get_default(mac);
    uint32_t h = esp_random();
    for (uint8_t m : mac) h = (h ^ m) * 16777619u;
    return h ^ h >> 15;
}

/* Sends one packet, copies times without a gap. The frequency is new for every group and the same for all its copies. */
static bool send(const char *what, const uint8_t payload[ASTR_PAYLOAD], int copies) {
    uint8_t tone[ASTR_TONES];
    astr_si5351 plan;
    uint32_t base;
    int good, tries = 0;
    do {
        uint16_t offset;
        do offset = astr_pick_offset_hz(random_number()); while (DIAL_HZ == 10138700 && offset > 1320);     /* on 30 m FT4 is above WSPR */
        base = DIAL_HZ + offset;
        good = astr_si5351_plan(REFERENCE_HZ, base, &plan);
    } while (good == 2 && ++tries < 20);                        /* 2: the phase could jump between tones here, see astr.h */
    astr_encode(payload, tone);
    if (!good) { Serial.println("This frequency is out of range"); return false; }
    Serial.printf("%s on %lu Hz, %d x 20 s\n", what, (unsigned long)base, copies);

    bool ok = si5351_prepare(write_chip, &plan, tone[0]);
    delay(10);                                                  /* the PLL settles */
    int64_t start = esp_timer_get_time();
    ok = ok && si5351_output_on(write_chip);
    /* every tone is timed from the start, so that small delays do not add up */
    for (int i = 1; ok && i < copies * ASTR_TONES; i++) {
        wait_until(start + i * (int64_t)ASTR_SYMBOL_MS * 1000);
        ok = si5351_tone(write_chip, &plan, tone[i % ASTR_TONES]);
    }
    if (ok) wait_until(start + copies * (int64_t)ASTR_TONES * ASTR_SYMBOL_MS * 1000);
    ok = si5351_off(write_chip) && ok;
    if (!ok) Serial.println("The Si5351 does not answer. Check the wiring.");
    return ok;
}

/* What goes in the everyday packet. For a tracker, take ASTR_BALLOON or another type, put in what the GPS says, and set gps to 0 while it has
 * no fix. Whatever is not set here is sent as "not measured". */
static astr_report report() {
    static uint8_t group = 0;
    astr_report r;
    astr_init(&r, ASTR_BEACON, CALLSIGN, NODE);
    r.lat_e7 = (int32_t)lround(LATITUDE * 1e7);
    r.lon_e7 = (int32_t)lround(LONGITUDE * 1e7);
    r.gps = 3;
    r.group = group++ & 7;
    r.altitude_m = ALTITUDE_M;
    r.what = WHAT;
    r.power_dbm = POWER_DBM;
    r.antenna = ANTENNA;
    r.temperature_mc = (int32_t)lroundf(temperatureRead() * 1000);   /* of the processor, some degrees above the air */
    if (PIN_BATTERY >= 0) r.battery_mv = (int32_t)(2 * analogReadMilliVolts(PIN_BATTERY));
    return r;
}

/* Your own measurements, up to five in a packet. The list of quantities is in astr.h. */
static int sensors(const astr_report &r, uint8_t payload[ASTR_PAYLOAD]) {
    astr_reading list[] = {
        {ASTR_TEMPERATURE, (int32_t)lroundf(temperatureRead() * 1000)},
        {ASTR_HOURS, (int32_t)(esp_timer_get_time() / 3600000)},  /* thousandths of an hour since the start */
    };
    return astr_pack_sensor(&r, 0, list, sizeof list / sizeof *list, payload);
}

static void stop(const char *why) { for (;;) { Serial.println(why); delay(5000); } }

void setup() {
    Serial.begin(115200);
    Wire.begin(PIN_SDA, PIN_SCL);
    Wire.setClock(400000);
    delay(50);
    bool found = si5351_off(write_chip);                        /* silent before anything else, also after a crash */
    delay(2000);
    uint8_t payload[ASTR_PAYLOAD];
    astr_report r = report();
    if (!found) stop("The Si5351 does not answer. Check the wiring.");
    if (!astr_pack(&r, payload)) stop("Put your callsign in config.h");
    astr_si5351 plan;
    if (!astr_si5351_plan(REFERENCE_HZ, DIAL_HZ + 1500, &plan)) stop("Put a frequency in config.h, from 4.7 to 112 MHz");
#if TEST_CARRIER
    if (!si5351_prepare(write_chip, &plan, 0) || !si5351_output_on(write_chip)) stop("The Si5351 does not answer. Check the wiring.");
    stop("Steady carrier 1500 Hz above the dial frequency");
#endif
}

void loop() {
    int64_t start = esp_timer_get_time();
    uint8_t payload[ASTR_PAYLOAD];
    astr_report r = report();
    /* a longer callsign goes out as a code, so its full form is sent as well, always first */
    if (astr_needs_name(r.callsign) && astr_pack_name(&r, payload)) send("Name", payload, 1);
    if (astr_pack(&r, payload)) send("Position", payload, REPEATS);
    if (SEND_SENSORS && sensors(r, payload)) send("Sensors", payload, 1);
    wait_until(start + INTERVAL_S * 1000000LL - random_number() % (INTERVAL_S * 100000UL));
}
