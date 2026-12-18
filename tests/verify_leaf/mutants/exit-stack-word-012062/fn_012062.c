#include "m68k.h"
#include "m68k_hand.h"

void hand_012062(struct cpu *c)
{
  SYNC(0x012062);
  CHARGE(70);
  wr16(c->a[7], 0);
  m68k_jump_to(c, 0x012086, 0x012062);
}
