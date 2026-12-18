#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_022A48(struct cpu *c)
{
  SYNC(0x022A48);

  uint16_t counter = gameplay_shared_counter_0_read();
  uint16_t remaining = (uint16_t)(counter - 0x38);
  gameplay_shared_counter_0_write(remaining);
  object_y_fixed_layout_high_byte_write(c->a[5], 0);

  m68k_flags_move8(c, 0);
  /* move.b leaves X unchanged from the earlier subi.w. */
  c->x = (uint8_t)(counter < 0x38);

  CHARGE(70 + 140 + 112 + 112);
  m68k_rts(c);
}
