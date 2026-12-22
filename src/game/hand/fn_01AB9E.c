#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_BOUNCE_FRAME 8
#define RESTING_SUBSTATE 4
#define BOUNCE_VELOCITY_Y 0xFD40
#define AIRBORNE_BIT 0x02
#define LAUNCH_CLEAR_BIT 0x02
#define BOUNCE_STATE 0x0B
#define STATE_STARTED_BIT 0x80
#define BOUNCE_ANIMATION 2

void hand_01AB9E(struct cpu *c)
{
  SYNC(0x01AB9E);

  uint32_t player = c->a[0];
  uint16_t shared_y = rd16(gameplay_shared_value);
  uint16_t y = player_object_layout_y_read(player);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | shared_y;
  m68k_flags_cmp16(c, y, shared_y, (uint16_t)(shared_y - y));
  if (shared_y <= y) {
    CHARGE(84 + 84 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t frame_index = object_slot_frame_index_read(player);
  m68k_flags_cmp8(c, LAST_BOUNCE_FRAME, frame_index, (uint8_t)(frame_index - LAST_BOUNCE_FRAME));
  if (frame_index > LAST_BOUNCE_FRAME) {
    player_object_layout_substate_write(player, RESTING_SUBSTATE);
    player_object_layout_y_write(player, shared_y);
    object_slot_velocity_x_write(player, 0);
    object_slot_velocity_y_write(player, 0);
    m68k_flags_move32(c, 0);
    CHARGE(84 + 84 + 70 + 112 + 56 + 112 + 84 + 168 + 112);
    m68k_rts(c);
    return;
  }

  object_slot_velocity_y_write(player, BOUNCE_VELOCITY_Y);
  player_object_layout_level_flag_write(player, 0);
  m68k_flags_move8(c, 0);
  player_object_layout_motion_flags_write(
      player, (uint8_t)(player_object_layout_motion_flags_read(player) | AIRBORNE_BIT));
  uint8_t launch_flags = player_object_layout_launch_flags_read(player);
  player_object_layout_launch_flags_write(player, (uint8_t)(launch_flags & ~LAUNCH_CLEAR_BIT));
  c->z = (uint8_t)((launch_flags & LAUNCH_CLEAR_BIT) == 0);
  CHARGE(84 + 84 + 70 + 112 + 70 + 112 + 112 + 140 + 140);

  SYNC(0x01ABDC);
  player_object_layout_state_write(player, BOUNCE_STATE);
  player_object_layout_state_write(
      player, (uint8_t)(player_object_layout_state_read(player) | STATE_STARTED_BIT));
  object_slot_frame_timer_write(player, 0);
  object_slot_animation_write(player, BOUNCE_ANIMATION);
  uint8_t next_frame = rd8(player_bounce_frame_index_table + object_slot_frame_index_read(player));
  c->d[0] = next_frame;
  object_slot_frame_index_write(player, next_frame);
  m68k_flags_move8(c, next_frame);
  CHARGE(112 + 140 + 112 + 112 + 28 + 84 + 98 + 84 + 112);
  m68k_rts(c);
}
