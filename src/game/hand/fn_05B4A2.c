#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05B4A2(struct cpu *c)
{
  SYNC(0x05B4A2);

  uint32_t current_score = score_read();
  c->d[4] = current_score;
  m68k_flags_move32(c, current_score);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
