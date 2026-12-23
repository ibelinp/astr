#pragma once
#include <cstddef>
#include <cstdint>
struct FakeWire {
    uint8_t buffer[32]; int count = 0;
    void begin(int, int) {}
    void setClock(int) {}
    void beginTransmission(int) { count = 0; }
    void write(uint8_t b) { buffer[count++] = b; }
    void write(const uint8_t *d, size_t n) { while (n--) write(*d++); }
    int endTransmission();
};
extern FakeWire Wire;
