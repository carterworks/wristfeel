#ifndef PSG_H
#define PSG_H

#include <stddef.h>
#include <stdint.h>

void psg_reset(void);
void psg_write(uint8_t value, uint64_t master_clock_time);
void psg_run_until(uint64_t master_clock_time, int16_t *mono_out, size_t count);
size_t psg_samples_until(uint64_t master_clock_time);

#endif
