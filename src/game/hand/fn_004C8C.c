#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C8C(struct cpu *c)
{
  SYNC(0x004C8C);
  uint8_t high_byte = (uint8_t)rd8(c->a[0]);
  c->a[0] += 1;
  c->d[2] = (c->d[2] & 0xFFFFFF00u) | high_byte;
  m68k_flags_move8(c, high_byte);
  CHARGE(56);
  m68k_jump_to(c, 0x004C8E, 0x004C8C);
}
