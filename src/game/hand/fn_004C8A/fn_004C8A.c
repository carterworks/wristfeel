#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C8A(struct cpu *c)
{
  SYNC(0x004C8A);
  uint8_t low_byte = (uint8_t)rd8(c->a[0]);
  c->a[0] += 1;
  c->d[6] = (c->d[6] & 0xFFFFFF00u) | low_byte;
  m68k_flags_move8(c, low_byte);
  CHARGE(56);
  m68k_jump_to(c, 0x004C8C, 0x004C8A);
}
