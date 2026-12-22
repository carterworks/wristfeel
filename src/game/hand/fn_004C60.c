#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define EMPTY_LENGTH 0

void hand_004C60(struct cpu *c)
{
  SYNC(0x004C60);
  c->d[3] = EMPTY_LENGTH;
  m68k_flags_move32(c, EMPTY_LENGTH);
  CHARGE(28);
  m68k_jump_to(c, 0x004C62, 0x004C60);
}
