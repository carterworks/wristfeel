#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE_STEP 4
#define MIRROR_BIT 0x80
#define VERTICAL_VARIANT 5

void hand_0385B2(struct cpu *c)
{
  SYNC(0x0385B2);
  uint32_t self = c->a[0];
  uint8_t state = level_object_state_read(self);
  level_object_state_write(self, (uint8_t)(state + NEXT_STATE_STEP));
  uint8_t variant = routine_4d4_object_variant_read(self);
  uint16_t row_offset = (uint16_t)(variant + variant);
  m68k_flags_add16(c, variant, variant, row_offset);
  c->d[0] = row_offset;
  uint32_t row = routine_4d4_pose_table + row_offset;
  object_slot_frame_write(self, routine_4d4_pose_row_frame_read(row));
  c->a[1] = row + routine_4d4_pose_row_mirrored;
  uint8_t mirrored = routine_4d4_pose_row_mirrored_read(row);
  m68k_flags_logic8(c, mirrored);
  int clocks = 0;
  clocks += 70 + 112 + 28 + 84 + 28 + 84 + 56 + 112 + 56;
  if (mirrored) {
    uint8_t flags = level_object_flags_read(self);
    c->z = (uint8_t)((flags & MIRROR_BIT) == 0);
    level_object_flags_write(self, (uint8_t)(flags | MIRROR_BIT));
    clocks += 56 + 140;
  } else {
    clocks += 70;
  }
  CHARGE(clocks);
  SYNC(0x038634);

  self = c->a[0];
  uint32_t offset_entry = routine_4d4_offset_table + (uint32_t)(int32_t)(int16_t)c->d[0];
  uint16_t offset = rd16(offset_entry);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | offset;
  variant = routine_4d4_object_variant_read(self);
  m68k_flags_cmp8(c, VERTICAL_VARIANT, variant, (uint8_t)(variant - VERTICAL_VARIANT));
  if (variant == VERTICAL_VARIANT) {
    uint16_t y = level_object_y_read(self);
    uint16_t moved_y = (uint16_t)(y + offset);
    level_object_y_write(self, moved_y);
    m68k_flags_add16(c, offset, y, moved_y);
    CHARGE(98 + 112 + 70 + 112 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t x = level_object_x_read(self);
  uint16_t moved_x = (uint16_t)(x + offset);
  level_object_x_write(self, moved_x);
  m68k_flags_add16(c, offset, x, moved_x);
  CHARGE(98 + 112 + 56 + 112 + 112);
  m68k_rts(c);
}
