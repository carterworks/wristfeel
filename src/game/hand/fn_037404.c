#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ROUTINE_2EC 0x2EC
#define OTHER_ROUTINE_FRAME_STEP 9
#define OTHER_ROUTINE_ROW_OFFSET 4

void hand_037404(struct cpu *c)
{
  SYNC(0x037404);

  uint32_t object = c->a[0];
  uint16_t row_offset = 0;
  CHARGE(28 + 84);
  if (object_slot_routine_read(object) == ROUTINE_2EC) {
    CHARGE(70);
  } else {
    object_slot_frame_write(object,
                            (uint8_t)(object_slot_frame_read(object) + OTHER_ROUTINE_FRAME_STEP));
    row_offset = OTHER_ROUTINE_ROW_OFFSET;
    CHARGE(56 + 140 + 28);
  }
  c->d[0] = row_offset;

  uint32_t row = follower_offset_by_routine_table + row_offset;
  uint16_t dx = rd16(row + frame_offset_row_dx);
  uint16_t dy = rd16(row + frame_offset_row_dy);
  CHARGE(98 + 98 + 84);
  if (follower_object_offset_negate_read(object) == 0) {
    CHARGE(70);
  } else {
    dx = (uint16_t)(0 - dx);
    dy = (uint16_t)(0 - dy);
    CHARGE(56 + 28 + 28);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | dx;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | dy;

  uint16_t x = level_object_x_read(object);
  level_object_x_write(object, (uint16_t)(x + dx));
  uint16_t y = level_object_y_read(object);
  uint16_t moved_y = (uint16_t)(y + dy);
  level_object_y_write(object, moved_y);
  m68k_flags_add16(c, dy, y, moved_y);
  CHARGE(112 + 112 + 112);
  m68k_rts(c);
}
