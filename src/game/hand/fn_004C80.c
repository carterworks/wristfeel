#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C80(struct cpu *c)
{
  SYNC(0x004C80);
  c->a[2] += c->d[2];
  CHARGE(56);
  m68k_jump_to(c, 0x004C82, 0x004C80);
}
