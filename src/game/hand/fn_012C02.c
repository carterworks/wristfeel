#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define OBJECT_LIMIT_X_MIN_VALUE 0x0EA8

void hand_012C02(struct cpu *c)
{
  SYNC(0x012C02);

  object_limit_x_min_write(OBJECT_LIMIT_X_MIN_VALUE);
  m68k_flags_move16(c, OBJECT_LIMIT_X_MIN_VALUE);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
