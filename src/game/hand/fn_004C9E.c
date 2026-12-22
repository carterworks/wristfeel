#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C9E(struct cpu *c)
{
  SYNC(0x004C9E);
  uint8_t length = (uint8_t)rd8(c->a[0]);
  c->a[0] += 1;
  c->d[3] = (c->d[3] & 0xFFFFFF00u) | length;
  m68k_flags_move8(c, length);
  CHARGE(56);
  m68k_jump_to(c, 0x004CA0, 0x004C9E);
}
