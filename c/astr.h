/* ASTR node library: turns telemetry into 100 tones. Plain C99, no allocation, no floating point in the encoder.
 *
 * One burst: 100 tones of 200 ms (20.0 s), 16 tones 5 Hz apart, constant amplitude, any start time.
 * Send tone t as  base frequency + 5 Hz * t.  Keep the phase continuous when changing tone.
 * For more range send the SAME 100 tones again, 2 or 4 times in all, back to back.
 */
#ifndef ASTR_H
#define ASTR_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
#define ASTR_TONES 100
#define ASTR_PAYLOAD 16
#define ASTR_SYMBOL_MS 200
#define ASTR_SPACING_HZ 5

/* What a packet is. SPEC.md, section 6, has the contents of each. */
enum { ASTR_BALLOON = 0, ASTR_BUOY = 1, ASTR_BEACON = 2, ASTR_TEXT = 3, ASTR_SENSOR = 4, ASTR_COMMAND = 5, ASTR_NAME = 6, ASTR_CUSTOM = 7,
       ASTR_MOVING = 8, ASTR_MESSAGE = 9, ASTR_LONG_TEXT = 10, ASTR_AIRCRAFT = 11, ASTR_EXTENSION = 15 };

#define ASTR_NONE INT32_MIN    /* not measured, or not known */

/* What a beacon, a moving node or an aircraft is, for `what`, and a beacon's antenna. */
enum { ASTR_HOME, ASTR_MOUNTAIN, ASTR_REPEATER, ASTR_WEATHER, ASTR_LIGHTHOUSE, ASTR_SCHOOL, ASTR_CLUB, ASTR_TEST };
enum { ASTR_WALKER, ASTR_BICYCLE, ASTR_MOTORCYCLE, ASTR_CAR, ASTR_TRUCK, ASTR_BOAT, ASTR_SHIP, ASTR_TRAIN, ASTR_ANIMAL };
enum { ASTR_AIRPLANE, ASTR_GLIDER, ASTR_HELICOPTER, ASTR_DRONE, ASTR_AIRSHIP, ASTR_PARAGLIDER, ASTR_ULTRALIGHT };
enum { ASTR_WIRE, ASTR_DIPOLE, ASTR_VERTICAL, ASTR_LOOP, ASTR_BEAM, ASTR_WHIP };

/* Integer units, so a node needs no floating point. Values out of range are limited, and ASTR_NONE is sent as "not measured".
 * Start with astr_init, which sets everything to that, and fill in what you have. Each type sends only the values listed with it. */
typedef struct {
    uint8_t uplink;        /* 0 node to ground, 1 ground to node */
    uint8_t rx_window;     /* 1: the node listens after this group of bursts */
    uint8_t type;          /* what the node is: ASTR_BALLOON, ASTR_BUOY, ASTR_BEACON, ASTR_MOVING or ASTR_AIRCRAFT */
    char callsign[13];     /* "N4IP", or longer such as "PJ4/N4IP": see astr_needs_name */
    uint8_t node;          /* 0..15, the 4 in N4IP-4 */
    /* all types */
    int32_t lat_e7, lon_e7;/* degrees * 10^7, as GPS chips give it, at the start of the first copy */
    uint8_t gps;           /* 0 no position, 1 old, 2 2D, 3 3D */
    uint8_t group;         /* 0..7, change it for each new group, not between repeats */
    int32_t battery_mv;    /* balloon and beacon 2000..5150 in steps of 25, the others 2000..5100 in steps of 50 */
    /* some types */
    int32_t altitude_m;    /* balloon and aircraft 0..40940, beacon and moving 0..5110 */
    int32_t speed_m_per_h; /* 88 km/h is 88000. Balloon 0..504 km/h, aircraft 0..1016, moving 0..254, buoy 0..6.2 (its drift) */
    int32_t course_deg;    /* 0 north, 90 east. Buoy, moving, aircraft */
    int32_t climb_cms;     /* cm/s. Balloon -800..700, aircraft -3150..3150 */
    int32_t temperature_mc;/* thousandths of a degree C. Balloon and beacon -90..36 degrees, buoy: of the water, -5..46.1 */
    int32_t solar_mv;      /* 0..6200. Balloon */
    int32_t wave_cm;       /* height of the waves, 0..2540. Buoy */
    int32_t wave_s;        /* and the time from one to the next, 0..30 */
    int32_t power_dbm;     /* of the transmitter, -10..52. Beacon */
    int32_t antenna;       /* ASTR_WIRE and so on. Beacon */
    int32_t what;          /* ASTR_HOME, ASTR_CAR, ASTR_GLIDER and so on. Beacon, moving, aircraft */
} astr_report;

/* A report with nothing measured and no position. */
void astr_init(astr_report *r, uint8_t type, const char *callsign, uint8_t node);

/* The position packet of the type in the report. All the pack functions return 0 if the callsign or the content cannot be sent, and
 * 1 if packed. The others use only uplink, rx_window, type, callsign and node of the report. */
int astr_pack(const astr_report *r, uint8_t payload[ASTR_PAYLOAD]);

/* 1 if this callsign is not of the usual form (one digit in place 2 or 3, up to 3 letters after). It is then sent as a
 * 22-bit code, and the node must also send astr_pack_name: first of all, and then at least every 10 minutes. */
int astr_needs_name(const char *callsign);
int astr_pack_name(const astr_report *r, uint8_t payload[ASTR_PAYLOAD]);

/* Up to 5 readings. Keep each one on the same page and in the same place, so that it can be followed over time. page: 0..31.
 * The value is in thousandths of the unit: 12.34 V is 12340. Out of range is limited. Quantity 0 leaves a place empty. */
typedef struct { uint8_t quantity; int32_t milli; } astr_reading;
int astr_pack_sensor(const astr_report *r, uint8_t page, const astr_reading *list, int count, uint8_t payload[ASTR_PAYLOAD]);
enum { ASTR_VOLTAGE = 1, ASTR_HIGH_VOLTAGE, ASTR_CURRENT, ASTR_HIGH_CURRENT, ASTR_POWER, ASTR_SMALL_POWER, ASTR_TEMPERATURE, ASTR_WIDE_TEMPERATURE, ASTR_HUMIDITY,
       ASTR_PRESSURE, ASTR_GROUND_PRESSURE, ASTR_WIND, ASTR_DIRECTION, ASTR_RAIN, ASTR_SUNLIGHT, ASTR_BRIGHTNESS, ASTR_UV, ASTR_LEVEL, ASTR_DISTANCE, ASTR_CO2, ASTR_DUST,
       ASTR_RADIATION, ASTR_MAGNETIC, ASTR_ACCELERATION, ASTR_ANGLE, ASTR_SATELLITES, ASTR_SECONDS, ASTR_HOURS, ASTR_SIGNAL, ASTR_PERCENT, ASTR_PH, ASTR_SALINITY,
       ASTR_FREQUENCY_ERROR, ASTR_COUNT, ASTR_NUMBER_A = 56 /* to 63: plain numbers 0..2047 with your own meaning, sent as number * 1000 */ };

/* Up to 15 characters of ASCII 32 to 95: capitals, digits, space and most signs. Small letters become capitals. */
int astr_pack_text(const astr_report *r, const char *text, uint8_t payload[ASTR_PAYLOAD]);
/* Up to 104 characters in up to 8 packets. part: 0 for the first. number: 0..15, a new one for each text. Returns how many parts there are. */
int astr_pack_long_text(const astr_report *r, uint8_t number, const char *text, uint8_t part, uint8_t payload[ASTR_PAYLOAD]);
/* Up to 9 characters to one station, or to everybody if `to` is "". number: 0..15, a new one for each message. */
int astr_pack_message(const astr_report *r, const char *to, uint8_t to_node, uint8_t number, const char *text, uint8_t payload[ASTR_PAYLOAD]);
/* 80 bits with your own meaning, described by your format number 0..1023. See the folder formats. */
int astr_pack_custom(const astr_report *r, uint16_t format, const uint8_t bits[10], uint8_t payload[ASTR_PAYLOAD]);

/* 16 bytes to 100 tones, each 0..15. */
void astr_encode(const uint8_t payload[ASTR_PAYLOAD], uint8_t tones[ASTR_TONES]);

/* Where to transmit: turns any random number into an audio frequency for tone 0, relative to the receiver's dial frequency.
 * The dial frequencies are those of WSPR, see SPEC.md. Spreads nodes over 300 to 2700 Hz and stays clear of WSPR at 1400 to 1625 Hz.
 * Pick once for each group of repeats and keep it for the whole group. */
uint16_t astr_pick_offset_hz(uint32_t random);

/* Si5351 with a fractional PLL (a + b/c) and an even integer output divider.
 * Fills the settings for base frequency + tone * 5 Hz: exact steps, base within about 1 Hz. b for tone t is b + t * b_step;
 * when that reaches c, subtract c and add 1 to a. The chip gets a tone byte by byte, so it takes a divider
 * with which a half-written tone hardly disturbs the phase. Returns 1, or 2 if no divider does that: this happens within 75 Hz below
 * multiples of ref/64, such as 28.125 MHz with 25 MHz. The settings still work, but another frequency is better. Returns 0 if the frequency is outside 4.7 to 112 MHz. */
typedef struct { uint32_t divider, a, b, c, b_step; } astr_si5351;
int astr_si5351_plan(uint32_t ref_hz, uint32_t base_hz, astr_si5351 *out);
#ifdef __cplusplus
}
#endif
#endif
