#ifndef RISTAR_NAMES_H
#define RISTAR_NAMES_H

#define selftest_counter 0xFFE000u
#define selftest_step 0x2
#define selftest_unused 0xFFE010u

static inline uint16_t selftest_counter_read(void)
{
  return rd16((uint32_t)selftest_counter);
}

#endif
