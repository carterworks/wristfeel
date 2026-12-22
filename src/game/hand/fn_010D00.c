#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COUNTER_0_START 9
#define COUNTER_1_START 7
#define TIMER_HIGH_BYTE 0x28

void hand_010D00(struct cpu *c)
{
  SYNC(0x010D00);

  gameplay_shared_counter_0_write(COUNTER_0_START);
  gameplay_shared_counter_1_write(COUNTER_1_START);
  wr8(level_effect_timer, TIMER_HIGH_BYTE);
  wr8(level_effect_timer + level_effect_timer_layout_low_byte, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 4 * 112 + 112);
  m68k_rts(c);
}
