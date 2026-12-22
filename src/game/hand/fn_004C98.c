#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LENGTH_MASK 0x0007u

void hand_004C98(struct cpu *c)
{
  SYNC(0x004C98);
  uint16_t length = (uint16_t)(c->d[3] & LENGTH_MASK);
  c->d[3] = (c->d[3] & 0xFFFF0000u) | length;
  m68k_flags_logic16(c, length);
  CHARGE(56);
  m68k_jump_to(c, 0x004C9C, 0x004C98);
}
