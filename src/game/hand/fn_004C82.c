#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C82(struct cpu *c)
{
  SYNC(0x004C82);
  uint8_t earlier = (uint8_t)rd8(c->a[2]);
  c->a[2] += 1;
  wr8(c->a[1], earlier);
  c->a[1] += 1;
  m68k_flags_move8(c, earlier);
  CHARGE(84);
  m68k_jump_to(c, 0x004C84, 0x004C82);
}
