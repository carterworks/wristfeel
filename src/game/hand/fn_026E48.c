#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define START_TILE_BASE 0x6508
#define START_LAYER 4
#define START_FRAME 0
#define START_ANIMATION 6
#define RUNNING_STATE 4
#define SCORE_RECORD 1
#define START_RISE 8

void hand_026E48(struct cpu *c)
{
  SYNC(0x026E48);

  uint32_t object = c->a[0];
  wr32(object + object_slot_script, routine_490_sprite_script);
  wr16(object + object_slot_tile_base, START_TILE_BASE);
  wr8(object + object_slot_layer, START_LAYER);
  wr8(object + object_slot_frame, START_FRAME);
  wr16(object + object_slot_animation, START_ANIMATION);
  wr16(object + level_object_x_fraction, 0);
  m68k_flags_move16(c, 0);
  CHARGE(70 + 168 + 112 + 112 + 112 + 112 + 112);

  SYNC(0x026F90);
  wr16(object + level_object_y_fraction, 0);
  wr16(object + object_slot_velocity_x, 0);
  wr16(object + object_slot_velocity_y, 0);
  wr8(object + object_slot_state, RUNNING_STATE);
  wr16(object + routine_29c_object_score_index, SCORE_RECORD);
  uint16_t y = level_object_y_read(object);
  uint16_t risen_y = (uint16_t)(y - START_RISE);
  level_object_y_write(object, risen_y);
  m68k_flags_sub16(c, START_RISE, y, risen_y);
  wr16(object + routine_29c_object_state_frames, 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 112 + 112 + 112 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
