#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRRORED 0x80u

void hand_024C8A(struct cpu *c)
{
  SYNC(0x024C8A);

  uint32_t object = c->a[0];
  uint8_t frame = object_slot_frame_read(object);
  uint32_t linked = (uint32_t)(int32_t)(int16_t)object_slot_next_read(object);
  c->a[1] = linked;
  uint32_t index = (uint32_t)frame + frame;
  c->d[0] = index;

  object_slot_routine_write(linked, rd16(linked_object_routine_by_frame_table + index));
  level_object_x_write(linked, level_object_x_read(object));
  level_object_y_write(linked, level_object_y_read(object));
  uint16_t x_offset = rd16(linked_object_x_offset_by_frame_table + index);
  uint16_t y_offset = rd16(linked_object_y_offset_by_frame_table + index);
  m68k_flags_move16(c, y_offset);
  /* add.w d0,d0 doubled a byte, so its carry, kept in X, is clear. */
  c->x = 0;
  uint8_t flags = object_slot_flags_read(object);
  c->z = (uint8_t)((flags & MIRRORED) == 0);
  CHARGE(28 + 84 + 84 + 28 + 126 + 140 + 140 + 98 + 98 + 112);
  if (flags & MIRRORED) {
    uint16_t negated = (uint16_t)(0 - x_offset);
    m68k_flags_sub16(c, x_offset, 0, negated);
    x_offset = negated;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x_offset;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | y_offset;

  SYNC(0x024CB8);
  uint16_t x = level_object_x_read(linked);
  uint16_t moved_x = (uint16_t)(x + x_offset);
  level_object_x_write(linked, moved_x);
  uint16_t y = level_object_y_read(linked);
  uint16_t moved_y = (uint16_t)(y + y_offset);
  level_object_y_write(linked, moved_y);
  m68k_flags_add16(c, y_offset, y, moved_y);
  CHARGE(112 + 112 + 112);
  m68k_rts(c);
}
