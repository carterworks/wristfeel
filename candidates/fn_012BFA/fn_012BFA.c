#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LIMIT_X_MIN_VALUE 0x2A8

void hand_012BFA(struct cpu *c)
{
  SYNC(0x012BFA);

  object_limit_x_min_write(LIMIT_X_MIN_VALUE);
  m68k_flags_move16(c, LIMIT_X_MIN_VALUE);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
