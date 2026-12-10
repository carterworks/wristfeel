#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00F000(struct cpu *c)
{
  SYNC(0x00F000);
  uint16_t counter = selftest_counter_read();
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)(counter + selftest_step);
  CHARGE(4);
  m68k_rts(c);
}
