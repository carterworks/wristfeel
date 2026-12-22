#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define START_TILE_BASE 0x6508
#define START_LAYER 2
#define TERRAIN_OFFSET 1
#define STATUS_HIGH_BIT_2 0x04
#define SCORE_RECORD 1
#define RUNNING_STATE 4
#define RUNNING_FRAME 2

void hand_02738C(struct cpu *c)
{
  SYNC(0x02738C);

  uint32_t object = c->a[0];
  wr32(object + object_slot_script, routine_490_sprite_script);
  wr16(object + object_slot_tile_base, START_TILE_BASE);
  wr8(object + object_slot_layer, START_LAYER);
  wr8(object + object_slot_terrain_offset, TERRAIN_OFFSET);
  uint8_t old_status = rd8(object + object_slot_status);
  wr8(object + object_slot_status, old_status | STATUS_HIGH_BIT_2);
  wr16(object + routine_490_object_score_index, SCORE_RECORD);
  m68k_flags_move16(c, SCORE_RECORD);
  CHARGE(70 + 168 + 112 + 112 + 112 + 140 + 112);

  SYNC(0x0275B2);

  wr16(object + object_slot_velocity_x, 0);
  wr16(object + object_slot_velocity_y, 0);
  wr16(object + level_object_x_fraction, 0);
  wr16(object + level_object_y_fraction, 0);
  wr8(object + object_slot_state, RUNNING_STATE);
  wr8(object + object_slot_frame, RUNNING_FRAME);
  m68k_flags_move8(c, RUNNING_FRAME);
  CHARGE(168 + 112 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
