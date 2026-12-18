#include "m68k.h"
#include "m68k_hand.h"

void hand_012062(struct cpu *c)
{
  SYNC(0x012062);
  CHARGE(70);
  m68k_jump_to(c, 0x012086u + 0u, 0x012062);
}
