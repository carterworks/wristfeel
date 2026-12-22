#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ROW_MASK 7

void hand_024BFE(struct cpu *c)
{
  SYNC(0x024BFE);

  uint8_t random = rd8(random_value + random_value_layout_high_word_low_byte);
  uint32_t row_offset = (uint32_t)(random & ROW_MASK) * 2;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | row_offset;
  uint16_t limit = rd16(random_timer_limit_table + row_offset);
  object_slot_timer_limit_write(c->a[0], limit);
  /* X comes from the add.w that doubled the index, which never carries. */
  c->x = 0;
  m68k_flags_move16(c, limit);

  CHARGE(84 + 56 + 28 + 154 + 112);
  m68k_rts(c);
}
