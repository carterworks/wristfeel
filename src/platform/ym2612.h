#ifndef YM2612_H
#define YM2612_H

#include <stddef.h>
#include <stdint.h>

void ym2612_reset(void);
void ym2612_write(uint8_t port, uint8_t value, uint64_t master_clock_time);
/* Bit 0 for timer A and bit 1 for timer B. */
uint8_t ym2612_expired_timers(uint64_t master_clock_time);
size_t ym2612_run_until(uint64_t master_clock_time, int16_t (*stereo_out)[2], size_t capacity);

#endif
