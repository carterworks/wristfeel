#ifndef Z80_TEST_HARNESS_H
#define Z80_TEST_HARNESS_H

#include <stdint.h>

#include "z80.h"

struct z80_case {
  const char *name;
  void (*run)(struct z80 *);
  void (*setup)(struct z80 *, uint8_t *ram);
  const char *(*check)(const struct z80 *, const uint8_t *ram);
  int64_t budget;
  int resume;
};

extern const struct z80_case z80_cases[];
extern const unsigned z80_case_count;

extern uint16_t z80_test_out_port;
extern uint8_t z80_test_out_value;

#endif
