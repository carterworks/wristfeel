#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRRORED 0x80u

void hand_034178(struct cpu *c)
{
  SYNC(0x034178);

  uint32_t object = c->a[0];
  uint8_t released = rd8(object + routine_5c_object_held_object_released);
  m68k_flags_move8(c, released);
  if (released != 0) {
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t held = (uint32_t)(int32_t)(int16_t)rd16(object + routine_5c_object_held_object);
  c->a[1] = held;
  level_object_x_write(held, level_object_x_read(object));
  level_object_y_write(held, level_object_y_read(object));
  uint32_t index = (uint32_t)object_slot_frame_read(object) * 2u;
  uint16_t x_offset = rd16(routine_5c_held_x_offset_table + index);
  uint16_t y_offset = rd16(routine_5c_held_y_offset_table + index);
  c->d[0] = y_offset;
  m68k_flags_move16(c, y_offset);
  /* add.w d0,d0 doubled a byte, so its carry, kept in X, is clear. */
  c->x = 0;
  uint8_t flags = object_slot_flags_read(object);
  c->z = (uint8_t)((flags & MIRRORED) == 0);
  CHARGE(84 + 56 + 84 + 140 + 140 + 28 + 84 + 28 + 98 + 98 + 112);
  if (flags & MIRRORED) {
    uint16_t negated = (uint16_t)(0 - x_offset);
    m68k_flags_sub16(c, x_offset, 0, negated);
    x_offset = negated;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x_offset;

  SYNC(0x0341A8);
  uint16_t y = level_object_y_read(held);
  uint16_t moved_y = (uint16_t)(y + y_offset);
  level_object_y_write(held, moved_y);
  m68k_flags_add16(c, y_offset, y, moved_y);
  uint16_t x = level_object_x_read(held);
  uint16_t moved_x = (uint16_t)(x + x_offset);
  level_object_x_write(held, moved_x);
  m68k_flags_add16(c, x_offset, x, moved_x);
  CHARGE(112 + 112 + 112);
  m68k_rts(c);
}
