#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define START_TILE_BASE 0x63F0
#define START_LAYER 3
#define SCORE_RECORD 0x23
#define RUNNING_STATE 4
#define RESUME_STATE 0x2C

void hand_02A0AE(struct cpu *c)
{
  SYNC(0x02A0AE);

  uint32_t object = c->a[0];
  wr32(object + object_slot_script, routine_494_sprite_script);
  wr16(object + object_slot_tile_base, START_TILE_BASE);
  wr8(object + object_slot_layer, START_LAYER);
  wr8(object + object_slot_terrain_offset, 0);
  wr16(object + state_timer_object_score_index, SCORE_RECORD);
  m68k_flags_move16(c, SCORE_RECORD);
  CHARGE(70 + 168 + 112 + 112 + 112 + 112);

  SYNC(0x02A4C2);

  wr16(object + object_slot_velocity_x, 0);
  wr16(object + object_slot_velocity_y, 0);
  wr16(object + level_object_x_fraction, 0);
  wr16(object + level_object_y_fraction, 0);
  wr8(object + object_slot_state, RUNNING_STATE);
  wr8(object + state_timer_object_resume_state, RESUME_STATE);
  wr16(object + counted_group_object_age_frames, 0);
  m68k_flags_move16(c, 0);
  CHARGE(168 + 112 + 112 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
