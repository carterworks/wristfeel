#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C92(struct cpu *c)
{
  SYNC(0x004C92);
  uint16_t word = (uint16_t)c->d[2];
  c->d[3] = (c->d[3] & 0xFFFF0000u) | word;
  m68k_flags_move16(c, word);
  CHARGE(28);
  m68k_jump_to(c, 0x004C94, 0x004C92);
}
