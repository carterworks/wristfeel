#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_022A50(struct cpu *c)
{
  SYNC(0x022A50);

  uint16_t counter = gameplay_shared_counter_1_read();
  uint16_t updated = (uint16_t)(counter + 0x40);
  gameplay_shared_counter_1_write(updated);
  m68k_flags_add16(c, 0x40, counter, updated);

  object_y_fixed_layout_high_byte_write(c->a[5], 0x7E);
  m68k_flags_move8(c, 0x7E);

  CHARGE(70 + 140 + 112 + 112);
  m68k_rts(c);
}
