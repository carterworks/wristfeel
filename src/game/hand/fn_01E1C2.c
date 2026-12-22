#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define AIRBORNE_BIT 0x02
#define FACING_BIT 0x01
#define AIRBORNE_ROWS 4

void hand_01E1C2(struct cpu *c)
{
  SYNC(0x01E1C2);
  uint32_t player = c->a[0];
  CHARGE(28 + 112);
  uint8_t motion = player_object_layout_motion_flags_read(player);
  uint8_t first_row = 0;
  if (motion & AIRBORNE_BIT) {
    first_row = AIRBORNE_ROWS;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  uint8_t frame = object_slot_frame_index_read(player);
  uint8_t row_slot = (uint8_t)(first_row + frame);
  m68k_flags_add8(c, frame, first_row, row_slot);
  uint8_t row_offset = rd8(held_object_offset_row_table + row_slot);
  c->d[0] = row_offset;
  uint32_t row = held_object_offset_table + row_offset;
  uint16_t dx = frame_offset_row_dx_read(row);
  uint16_t dy = frame_offset_row_dy_read(row);
  m68k_flags_move16(c, dy);
  CHARGE(84 + 98 + 98 + 98 + 112);
  uint8_t facing = player_object_layout_motion_flags_read(player);
  c->z = (uint8_t)((facing & FACING_BIT) == 0);
  if (facing & FACING_BIT) {
    uint16_t mirrored = (uint16_t)-dx;
    m68k_flags_sub16(c, dx, 0, mirrored);
    dx = mirrored;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | dx;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | dy;
  SYNC(0x01E1E8);

  player = c->a[0];
  uint16_t offset_x = (uint16_t)c->d[1];
  uint16_t offset_y = (uint16_t)c->d[2];
  uint16_t player_x = player_object_layout_x_read(player);
  uint16_t player_y = player_object_layout_y_read(player);
  uint16_t held_x = (uint16_t)(offset_x + player_x);
  uint16_t held_y = (uint16_t)(offset_y + player_y);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | held_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | held_y;
  m68k_flags_add16(c, player_y, offset_y, held_y);
  uint32_t held = (uint32_t)(int32_t)(int16_t)player_object_layout_held_object_read(player);
  c->a[1] = held;
  wr16(held + object_slot_position_x, held_x);
  wr16(held + object_slot_position_y, held_y);
  m68k_flags_logic8(c, (uint8_t)c->d[0]);
  CHARGE(84 + 84 + 84 + 84 + 84 + 28 + 112);
  m68k_rts(c);
}
