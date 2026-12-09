#ifndef DIFFTEST_H
#define DIFFTEST_H

#include <stdint.h>

#include "m68k.h"
#include "bus.h"

struct difftest_case {
  const char *name;
  const char *family;
  uint8_t bytes[10];
  int len;
  void (*fn)(struct cpu *c);
};

extern const struct difftest_case difftest_cases[];
extern const int difftest_case_count;

#endif
