#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C66(struct cpu *c)
{
  SYNC(0x004C66);
  uint8_t flags = (uint8_t)rd8(c->a[0]);
  c->a[0] += 1;
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | flags;
  m68k_flags_move8(c, flags);
  CHARGE(56);
  m68k_jump_to(c, 0x004C68, 0x004C66);
}
