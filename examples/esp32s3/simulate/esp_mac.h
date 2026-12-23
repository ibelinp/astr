#pragma once
#include <cstdint>
inline int esp_efuse_mac_get_default(uint8_t *m) { for (int i = 0; i < 6; i++) m[i] = (uint8_t)(i * 37 + 1); return 0; }
