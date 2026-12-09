#ifndef Z80_DIFFTEST_H
#define Z80_DIFFTEST_H

#include <stdint.h>

struct z80;

enum {
  Z80DIFF_GROUP_MAIN = 0,
  Z80DIFF_GROUP_CB,
  Z80DIFF_GROUP_ED,
  Z80DIFF_GROUP_DD,
  Z80DIFF_GROUP_FD,
  Z80DIFF_GROUP_DDCB,
  Z80DIFF_GROUP_FDCB,
  Z80DIFF_GROUP_DRIVER,
  Z80DIFF_GROUP_COUNT
};

enum {
  Z80DIFF_KIND_DOCUMENTED = 0,
  Z80DIFF_KIND_DRIVER = 1
};

struct z80_difftest_case {
  const char *name;
  const char *mnemonic;
  const char *klass;
  uint8_t group;
  uint8_t length;
  uint8_t kind;
  uint16_t encoding_id;
  int8_t disp;
  uint16_t imm;
  uint8_t bytes[6];
  void (*run)(struct z80 *);
};

struct z80_difftest_group {
  const char *name;
  const struct z80_difftest_case *cases;
  unsigned count;
  uint8_t group;
};

extern const struct z80_difftest_group z80_difftest_groups[];
extern const unsigned z80_difftest_group_count;

#endif
