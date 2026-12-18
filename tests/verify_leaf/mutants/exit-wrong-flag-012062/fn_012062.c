#include "m68k.h"
#include "m68k_hand.h"

void hand_012062(struct cpu *c)
{
  SYNC(0x012062);
  c->z = (uint8_t)(!c->z);
  CHARGE(70);
  m68k_jump_to(c, 0x012086, 0x012062);
}
