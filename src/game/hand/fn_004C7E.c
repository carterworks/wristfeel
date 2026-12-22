#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C7E(struct cpu *c)
{
  SYNC(0x004C7E);
  c->a[2] = c->a[1];
  CHARGE(28);
  m68k_jump_to(c, 0x004C80, 0x004C7E);
}
