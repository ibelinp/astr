/* Just enough of the Arduino functions to run main.cpp on a computer, with a clock of its own. */
#pragma once
#include <cmath>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
extern int64_t now_us;
void delay(uint32_t ms);
inline float temperatureRead() { return 31.4f; }
inline uint32_t analogReadMilliVolts(int) { return 1860; }
#ifndef __APPLE__
inline size_t strlcpy(char *d, const char *s, size_t n) { snprintf(d, n, "%s", s); return strlen(s); }
#endif
struct FakeSerial {
    void begin(int) {}
    void println(const char *s) { fprintf(stderr, "%8.1f s  %s\n", now_us / 1e6, s); }
    void printf(const char *f, ...) { va_list a; va_start(a, f); fprintf(stderr, "%8.1f s  ", now_us / 1e6); vfprintf(stderr, f, a); va_end(a); }
};
extern FakeSerial Serial;
