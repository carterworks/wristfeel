#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C7C(struct cpu *c)
{
  SYNC(0x004C7C);
  uint16_t length = (uint16_t)c->d[3];
  uint16_t biased = (uint16_t)(length + 1);
  c->d[3] = (c->d[3] & 0xFFFF0000u) | biased;
  m68k_flags_add16(c, 1, length, biased);
  CHARGE(28);
  m68k_jump_to(c, 0x004C7E, 0x004C7C);
}
