#pragma once
#include <cstdint>
extern int64_t now_us;
inline int64_t esp_timer_get_time() { return now_us += 2; }
