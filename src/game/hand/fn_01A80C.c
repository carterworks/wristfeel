#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HALF_DIRECTION 0x10
#define DIRECTION_SHIFT 5
#define ROW_BYTES 4
#define KEEP_FACING 2
#define FLIPPED_BIT 0x80
#define UPSIDE_DOWN_BIT 0x40
#define FACING_LEFT_BIT 0x01

void hand_01A80C(struct cpu *c)
{
  SYNC(0x01A80C);

  uint32_t player = c->a[0];
  c->a[1] = player_move_angle_pose_table;
  uint8_t angle = (uint8_t)(player_object_layout_move_angle_read(player) + HALF_DIRECTION);
  uint32_t row_offset = (uint32_t)(angle >> DIRECTION_SHIFT) * ROW_BYTES;
  c->d[0] = row_offset;
  c->x = 0;
  uint32_t row = c->a[1] + row_offset;
  uint8_t animation_id = rd8(row + move_angle_pose_row_animation_id);
  player_object_layout_animation_id_write(player, animation_id);
  uint8_t facing = rd8(row + move_angle_pose_row_facing);
  c->d[1] = facing;
  m68k_flags_cmp8(c, KEEP_FACING, facing, (uint8_t)(facing - KEEP_FACING));
  int clocks = 0;
  clocks += 84 + 28 + 84 + 56 + 112 + 28 + 28 + 28 + 98 + 84 + 98 + 56;
  if (facing == KEEP_FACING) {
    clocks += 70;
  } else {
    clocks += 56;
    CHARGE(clocks);

    SYNC(0x01A836);
    object_slot_flags_write(player, (uint8_t)(object_slot_flags_read(player) & ~FLIPPED_BIT));
    player_object_layout_motion_flags_write(
        player, (uint8_t)(player_object_layout_motion_flags_read(player) & ~FACING_LEFT_BIT));
    m68k_flags_move8(c, facing);
    clocks = 140 + 140 + 28;
    if (facing == 0) {
      clocks += 70;
    } else {
      object_slot_flags_write(player, (uint8_t)(object_slot_flags_read(player) | FLIPPED_BIT));
      player_object_layout_motion_flags_write(
          player, (uint8_t)(player_object_layout_motion_flags_read(player) | FACING_LEFT_BIT));
      c->z = 1;
      clocks += 56 + 140 + 140;
    }
  }
  CHARGE(clocks);

  SYNC(0x01A852);
  uint8_t flags = object_slot_flags_read(player);
  object_slot_flags_write(player, (uint8_t)(flags & ~UPSIDE_DOWN_BIT));
  uint8_t upside_down = rd8(c->a[1] + c->d[0] + move_angle_pose_row_upside_down);
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | upside_down;
  m68k_flags_move8(c, upside_down);
  if (upside_down == 0) {
    CHARGE(140 + 98 + 70 + 112);
    m68k_rts(c);
    return;
  }
  object_slot_flags_write(player, (uint8_t)(object_slot_flags_read(player) | UPSIDE_DOWN_BIT));
  c->z = 1;
  CHARGE(140 + 98 + 56 + 140 + 112);
  m68k_rts(c);
}
