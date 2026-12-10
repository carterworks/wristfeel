#include "m68k.h"
#include "m68k_hand.h"

#define OBJECT_A_Y_HIGH_BYTE 0xFFFFE6A8u
#define Y_PAGE 2u

void hand_05844A(struct cpu *c)
{
  SYNC(0x05844A);

  wr8(OBJECT_A_Y_HIGH_BYTE, Y_PAGE);
  m68k_flags_move8(c, Y_PAGE);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
