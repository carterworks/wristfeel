#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C7A(struct cpu *c)
{
  SYNC(0x004C7A);
  uint8_t distance = (uint8_t)rd8(c->a[0]);
  c->a[0] += 1;
  c->d[2] = (c->d[2] & 0xFFFFFF00u) | distance;
  m68k_flags_move8(c, distance);
  CHARGE(56);
  m68k_jump_to(c, 0x004C7C, 0x004C7A);
}
