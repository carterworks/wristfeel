#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ROW_SHIFT 4

void hand_047F04(struct cpu *c)
{
  SYNC(0x047F04);

  uint32_t object = c->a[0];
  c->a[1] = (uint32_t)(int32_t)(int16_t)object_slot_next_read(object);
  uint8_t substate = level_object_substate_read(object);
  uint16_t row_offset = (uint16_t)(substate << ROW_SHIFT);
  c->d[0] = row_offset;
  /* X keeps the last bit the lsl.w shifted out, which is zero for a byte index. */
  c->x = 0;
  uint32_t row = linked_object_setup_table + row_offset;
  uint32_t child = c->a[1];

  object_slot_routine_write(child, linked_object_setup_row_routine_read(row));
  wr8(child + object_slot_timer_limit, linked_object_setup_row_child_timer_limit_high_read(row));
  uint16_t x = linked_object_setup_row_x_read(row);
  level_object_x_write(child, x);
  m68k_flags_move16(c, x);
  CHARGE(84 + 28 + 84 + 42 + 56 + 126 + 154 + 154);

  SYNC(0x047F20);
  level_object_y_write(child, linked_object_setup_row_y_read(row));
  wr32(child + object_slot_facing, linked_object_setup_row_child_facing_long_read(row));
  uint32_t last = linked_object_setup_row_child_state_scratch_long_read(row);
  wr32(child + object_slot_state_scratch, last);
  m68k_flags_move32(c, last);
  CHARGE(154 + 210 + 210 + 112);
  m68k_rts(c);
}
