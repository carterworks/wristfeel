#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_COLOUR 15

void hand_05556C(struct cpu *c)
{
  SYNC(0x05556C);
  c->d[7] = LAST_COLOUR;
  m68k_flags_move32(c, LAST_COLOUR);
  CHARGE(28);
  m68k_jump_to(c, 0x05556E, 0x05556C);
}
