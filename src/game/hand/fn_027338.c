#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define JITTER_INDEX_MASK 0x0E

void hand_027338(struct cpu *c)
{
  SYNC(0x027338);

  uint32_t object = c->a[0];
  object_slot_position_x_write(object, 0);
  object_slot_position_y_write(object, 0);

  uint8_t substate = level_object_substate_read(object);
  uint16_t base_index = (uint16_t)(substate * 2);
  m68k_flags_add16(c, substate, substate, base_index);
  uint16_t base_x = rd16(object_x_by_substate_table + base_index);
  level_object_x_write(object, base_x);

  uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
  uint16_t jitter_index = frame_low & JITTER_INDEX_MASK;
  uint16_t jitter = rd16(object_x_jitter_table + jitter_index);
  c->d[0] = jitter;
  uint16_t x = (uint16_t)(base_x + jitter);
  level_object_x_write(object, x);
  m68k_flags_add16(c, jitter, base_x, x);

  CHARGE(168 + 168 + 28 + 84 + 28 + 154 + 84 + 56 + 98 + 112 + 112);
  m68k_rts(c);
}
