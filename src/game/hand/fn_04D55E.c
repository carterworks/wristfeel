#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_MIRRORED_SUBSTATE 1
#define MIRROR_FRAME_BIT 0x10u

void hand_04D55E(struct cpu *c)
{
  SYNC(0x04D55E);

  uint32_t object = c->a[0];
  uint32_t index = (uint32_t)level_object_substate_read(object) * 2u;
  c->d[0] = index;
  object_slot_velocity_x_write(object, rd16(routine_324_start_velocity_x_table + index));
  object_slot_velocity_y_write(object, rd16(routine_324_start_velocity_y_table + index));
  uint16_t x_offset = rd16(routine_324_start_x_offset_table + index);
  uint16_t y_offset = rd16(routine_324_start_y_offset_table + index);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x_offset;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | y_offset;
  uint16_t x = level_object_x_read(object);
  uint16_t moved_x = (uint16_t)(x + x_offset);
  level_object_x_write(object, moved_x);
  m68k_flags_add16(c, x_offset, x, moved_x);
  CHARGE(28 + 84 + 28 + 154 + 154 + 98 + 98 + 112);

  SYNC(0x04D57E);
  uint16_t y = level_object_y_read(object);
  uint16_t moved_y = (uint16_t)(y + y_offset);
  level_object_y_write(object, moved_y);
  m68k_flags_add16(c, y_offset, y, moved_y);
  uint8_t substate = level_object_substate_read(object);
  m68k_flags_cmp8(c, LAST_MIRRORED_SUBSTATE, substate,
                  (uint8_t)(substate - LAST_MIRRORED_SUBSTATE));
  unsigned charge = 112 + 112;
  if ((int8_t)substate > LAST_MIRRORED_SUBSTATE) {
    charge += 70;
  } else {
    uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
    c->z = (uint8_t)((frame_low & MIRROR_FRAME_BIT) == 0);
    charge += 56 + 112;
    if ((frame_low & MIRROR_FRAME_BIT) == 0) {
      charge += 70;
    } else {
      uint16_t velocity_x = object_slot_velocity_x_read(object);
      uint16_t mirrored = (uint16_t)(0 - velocity_x);
      object_slot_velocity_x_write(object, mirrored);
      m68k_flags_sub16(c, velocity_x, 0, mirrored);
      charge += 56 + 112;
    }
  }
  CHARGE(charge + 112);
  m68k_rts(c);
}
