#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_STEADY_FRAME 0x1C
#define FIRST_SLOWING_FRAME 0x24
#define LAST_BUTTON_LOCK_FRAME 0x28
#define FINAL_FRAME 0x34
#define DIRECTION_BITS 0x0F
#define ACTION_BUTTONS 0x60
#define SLOWING_STEP 0x18
#define ENDED_SUBSTATE 1
#define BUTTON_SUBSTATE 2

void hand_01A038(struct cpu *c)
{
  SYNC(0x01A038);

  uint32_t player = c->a[0];
  uint8_t frames = player_object_layout_state_frames_read(player);
  m68k_flags_cmp8(c, LAST_STEADY_FRAME, frames, (uint8_t)(frames - LAST_STEADY_FRAME));
  CHARGE(112);
  if (frames <= LAST_STEADY_FRAME) {
    CHARGE(70);
  } else {
    uint8_t direction = (uint8_t)(pad_state_bytes_held_read(pad1_state) & DIRECTION_BITS);
    c->d[0] = direction;
    m68k_flags_logic8(c, direction);
    CHARGE(56 + 28 + 84);
    if (direction == 0) {
      CHARGE(70);
    } else {
      c->a[1] = player_held_direction_angle_table;
      uint8_t angle = rd8(player_held_direction_angle_table + direction);
      c->d[0] = angle;
      uint8_t aim = player_object_layout_aim_angle_read(player);
      m68k_flags_cmp8(c, aim, angle, (uint8_t)(angle - aim));
      CHARGE(56 + 84 + 98 + 84);
      if (angle != aim) {
        player_object_layout_substate_write(player, ENDED_SUBSTATE);
        m68k_flags_move8(c, ENDED_SUBSTATE);
        CHARGE(70 + 112 + 112);
        m68k_rts(c);
        return;
      }
      CHARGE(56);
    }
  }
  frames = player_object_layout_state_frames_read(player);
  m68k_flags_cmp8(c, FIRST_SLOWING_FRAME, frames, (uint8_t)(frames - FIRST_SLOWING_FRAME));
  CHARGE(112);
  if (frames < FIRST_SLOWING_FRAME) {
    CHARGE(70);
  } else {
    uint16_t speed = player_object_layout_ground_speed_read(player);
    uint16_t slowed = (uint16_t)(speed - SLOWING_STEP);
    player_object_layout_ground_speed_write(player, slowed);
    m68k_flags_sub16(c, SLOWING_STEP, speed, slowed);
    CHARGE(56 + 140);
  }

  SYNC(0x01A066);
  frames = player_object_layout_state_frames_read(player);
  m68k_flags_cmp8(c, FINAL_FRAME, frames, (uint8_t)(frames - FINAL_FRAME));
  if (frames == FINAL_FRAME) {
    player_object_layout_substate_write(player, ENDED_SUBSTATE);
    m68k_flags_move8(c, ENDED_SUBSTATE);
    CHARGE(112 + 70 + 112 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t buttons = (uint8_t)(pad_state_bytes_held_read(pad1_state) & ACTION_BUTTONS);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | buttons;
  m68k_flags_logic8(c, buttons);
  CHARGE(112 + 56 + 84 + 56);
  if (buttons == 0) {
    CHARGE(56 + 112);
    m68k_rts(c);
    return;
  }
  frames = player_object_layout_state_frames_read(player);
  m68k_flags_cmp8(c, LAST_BUTTON_LOCK_FRAME, frames, (uint8_t)(frames - LAST_BUTTON_LOCK_FRAME));
  CHARGE(70 + 112);
  if (frames <= LAST_BUTTON_LOCK_FRAME) {
    CHARGE(56 + 112);
    m68k_rts(c);
    return;
  }
  player_object_layout_substate_write(player, BUTTON_SUBSTATE);
  m68k_flags_move8(c, BUTTON_SUBSTATE);
  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
