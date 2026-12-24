/* Your settings. Everything you normally need to change is here. */
#pragma once

#ifndef CALLSIGN
#define CALLSIGN ""             /* your own callsign. Nothing is sent while this is empty */
#endif
#ifndef DIAL_HZ
#define DIAL_HZ 0               /* the WSPR dial frequency of your band. The signal is 305 to 2700 Hz above it, but never on top of WSPR.
                                   80 m 3568600, 40 m 7038600, 30 m 10138700, 20 m 14095600, 17 m 18104600, 15 m 21094600, 10 m 28124600 */
#endif
#ifndef NODE
#define NODE 0                  /* 0 to 15, the 4 in N4IP-4 */
#endif
#ifndef LATITUDE
#define LATITUDE 0.0            /* where the beacon stands, in degrees. South and west are negative */
#define LONGITUDE 0.0
#define ALTITUDE_M 0
#endif

#ifndef WHAT
#define WHAT ASTR_NONE          /* what the beacon is: ASTR_HOME, ASTR_MOUNTAIN, ASTR_SCHOOL and so on, see astr.h. ASTR_NONE says nothing */
#define POWER_DBM ASTR_NONE     /* 10 is 10 mW, 20 is 100 mW */
#define ANTENNA ASTR_NONE       /* ASTR_WIRE, ASTR_DIPOLE, ASTR_VERTICAL and so on */
#endif

#ifndef REPEATS
#define REPEATS 1               /* 1, 2 or 4 copies of 20 s. More copies reach further */
#endif
#ifndef INTERVAL_S
#define INTERVAL_S 600          /* from one transmission to the next. A random part of up to a tenth is taken off */
#endif
#ifndef SEND_SENSORS
#define SEND_SENSORS 0          /* 1: also send a sensor packet each time, see sensors() in main.cpp */
#endif

/* The crystal on the Si5351 board, in Hz: 25000000 or 27000000 on most. Set TEST_CARRIER to 1, measure the
 * frequency, and put in REFERENCE_HZ * measured / wanted. */
#ifndef REFERENCE_HZ
#define REFERENCE_HZ 25000000
#endif
#ifndef TEST_CARRIER
#define TEST_CARRIER 0          /* 1: a steady carrier 1500 Hz above the dial, for as long as it has power */
#endif

#define PIN_SDA 8
#define PIN_SCL 9
#ifndef PIN_BATTERY
#define PIN_BATTERY -1          /* a pin that measures the battery through two equal resistors, or -1 */
#endif
