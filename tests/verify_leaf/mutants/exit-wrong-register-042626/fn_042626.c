#include "m68k.h"
#include "m68k_hand.h"

void hand_042626(struct cpu *c)
{
  SYNC(0x042626);
  CHARGE(84 + 84);
  c->a[1] = 0x00042632u;
  c->a[1] += 1;
  m68k_jump_to(c, 0x006C90, 0x04262C);
}
