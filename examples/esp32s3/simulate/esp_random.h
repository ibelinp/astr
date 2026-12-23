#pragma once
#include <cstdint>
inline uint32_t esp_random() { static uint32_t x = 2463534242u; x ^= x << 13; x ^= x >> 17; return x ^= x << 5; }
