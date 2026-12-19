#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SINK_VELOCITY 0x200u
#define SCREEN_Y_LIMIT 0x110u
#define SCREEN_Y_STEP 2u
#define SCREEN_UPDATE_HOLD_BIT 0x02u
#define LAST_ANIMATION 0x27u
#define FINAL_ANIMATION 0x26u
#define AIRBORNE_BIT 0x02u
#define MOTION_BIT_5 0x20u

void hand_0188B8(struct cpu *c)
{
  SYNC(0x0188B8);
  uint32_t player = c->a[0];
  object_slot_velocity_y_write(player, SINK_VELOCITY);
  uint8_t timer = object_slot_frame_timer_read(player);
  uint16_t screen_y = rd16(player + player_object_layout_screen_y);
  uint16_t doubled = (uint8_t)(timer + timer);
  uint16_t reach = (uint16_t)(doubled + screen_y);
  c->d[1] = reach;
  CHARGE(112 + 28 + 84 + 28 + 84 + 56);
  if (reach <= SCREEN_Y_LIMIT) {
    m68k_flags_cmp16(c, SCREEN_Y_LIMIT, reach, (uint16_t)(reach - SCREEN_Y_LIMIT));
    /* add.w is the last instruction before the sync that sets X */
    c->x = (uint8_t)(((uint32_t)doubled + screen_y) >> 16);
    CHARGE(70);
  } else {
    uint16_t raised = (uint16_t)(screen_y - SCREEN_Y_STEP);
    wr16(player + player_object_layout_screen_y, raised);
    m68k_flags_sub16(c, SCREEN_Y_STEP, screen_y, raised);
    /* subq sets X like C */
    c->x = c->c;
    CHARGE(56 + 112);
  }
  SYNC(0x0188D4);

  player = c->a[0];
  object_screen_update_mode_write((uint8_t)(object_screen_update_mode_read() | SCREEN_UPDATE_HOLD_BIT));
  uint8_t step_frames = rd8(player_animation_script_frames_table + object_slot_frame_index_read(player));
  c->d[0] = step_frames;
  timer = object_slot_frame_timer_read(player);
  if (step_frames != timer) {
    uint8_t next_timer = (uint8_t)(timer + 1);
    object_slot_frame_timer_write(player, next_timer);
    m68k_flags_add8(c, 1, timer, next_timer);
    /* addq sets X like C */
    c->x = c->c;
    CHARGE(168 + 28 + 84 + 98 + 84 + 56 + 112 + 112);
    m68k_rts(c);
    return;
  }
  m68k_flags_cmp8(c, timer, step_frames, 0);
  CHARGE(168 + 28 + 84 + 98 + 84 + 70);
  SYNC(0x0188F2);

  player = c->a[0];
  object_screen_update_mode_write(0);
  uint16_t animation = rd16(player + player_object_layout_animation_id);
  if (animation != LAST_ANIMATION) {
    object_slot_frame_timer_write(player, 1);
    uint8_t index = object_slot_frame_index_read(player);
    uint16_t offset = (uint16_t)(index * 2);
    uint16_t next_animation = rd16(player_animation_script_ids_table + offset);
    c->d[0] = next_animation;
    wr16(player + player_object_layout_animation_id, next_animation);
    uint8_t next_index = (uint8_t)(index + 1);
    object_slot_frame_index_write(player, next_index);
    m68k_flags_add8(c, 1, index, next_index);
    /* addq sets X like C */
    c->x = c->c;
    CHARGE(140 + 112 + 84 + 112 + 28 + 84 + 28 + 98 + 84 + 112 + 112);
    m68k_rts(c);
    return;
  }
  wr16(player + player_object_layout_animation_id, FINAL_ANIMATION);
  object_slot_velocity_y_write(player, SINK_VELOCITY);
  wr8(player + player_object_layout_state, (uint8_t)(((player >> 16) & 0xFFu) == 0xFFu ? 0 : AIRBORNE_BIT));
  uint8_t motion = rd8(player + player_object_layout_motion_flags);
  wr8(player + player_object_layout_motion_flags, (uint8_t)(motion | AIRBORNE_BIT));
  motion = rd8(player + player_object_layout_motion_flags);
  wr8(player + player_object_layout_motion_flags, (uint8_t)(motion & ~MOTION_BIT_5));
  m68k_flags_move8(c, 0);
  c->z = (uint8_t)((motion & MOTION_BIT_5) == 0);
  CHARGE(140 + 112 + 70 + 112 + 112 + 112 + 140 + 140 + 112);
  m68k_rts(c);
}
