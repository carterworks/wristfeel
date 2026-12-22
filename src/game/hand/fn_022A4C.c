#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_022A4C(struct cpu *c)
{
  SYNC(0x022A4C);

  uint16_t counter = gameplay_shared_counter_1_read();
  uint16_t remaining = (uint16_t)(counter - 0x40);
  gameplay_shared_counter_1_write(remaining);
  m68k_flags_sub16(c, 0x40, counter, remaining);

  uint32_t object = c->a[5];
  object_y_fixed_layout_high_byte_write(object, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 140 + 112 + 112);
  m68k_rts(c);
}
