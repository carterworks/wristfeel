#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HIDDEN_FLAG 0x02
#define TILE_STEP 0x6000
#define START_LAYER 2
#define RUNNING_STATE 4
#define RESUME_STATE 0x18
#define START_ANIMATION 4
#define SCORE_RECORD 0x0D

void hand_0230F4(struct cpu *c)
{
  SYNC(0x0230F4);

  uint32_t object = c->a[0];
  wr8(object + level_object_substate, rd8(object + object_slot_frame));
  wr32(object + object_slot_script, routine_410_sprite_script);
  wr8(object + object_slot_flags, rd8(object + object_slot_flags) | HIDDEN_FLAG);
  uint16_t tile_base = rd16(object + object_slot_tile_base);
  uint16_t moved_tile_base = (uint16_t)(tile_base + TILE_STEP);
  wr16(object + object_slot_tile_base, moved_tile_base);
  wr16(object + state_timer_object_state_frames, 0);
  /* X comes from the addi; the bset and the moves leave X alone. */
  m68k_flags_add16(c, TILE_STEP, tile_base, moved_tile_base);
  m68k_flags_move16(c, 0);
  CHARGE(70 + 140 + 168 + 140 + 140 + 112);

  SYNC(0x023302);

  wr8(object + object_slot_layer, START_LAYER);
  wr8(object + object_slot_state, RUNNING_STATE);
  wr8(object + state_timer_object_resume_state, RESUME_STATE);
  wr16(object + object_slot_animation, START_ANIMATION);
  wr16(object + state_timer_object_score_index, SCORE_RECORD);
  wr16(object + object_slot_velocity_x, 0);
  wr16(object + object_slot_velocity_y, 0);
  m68k_flags_move32(c, 0);
  CHARGE(112 + 112 + 112 + 112 + 112 + 168 + 112);
  m68k_rts(c);
}
