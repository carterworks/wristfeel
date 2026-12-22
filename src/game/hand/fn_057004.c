#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_057004(struct cpu *c)
{
  SYNC(0x057004);

  level_stream_count_0_write(0);
  level_stream_count_1_write(0x0144);
  m68k_flags_move16(c, 0x0144);

  CHARGE(140 + 140 + 112);
  m68k_rts(c);
}
