#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TILE_BASE_STEP 0x6000
#define START_LAYER 2
#define START_X 0x10
#define WALK_STATE 4
#define START_SCORE_INDEX 0x1E
#define START_RESUME_STATE 0x18
#define START_WALK_SPEED 0x40

void hand_028E60(struct cpu *c)
{
  SYNC(0x028E60);

  uint32_t object = c->a[0];
  object_slot_script_write(object, routine_470_sprite_script);
  uint16_t tile_base = object_slot_tile_base_read(object);
  object_slot_tile_base_write(object, (uint16_t)(tile_base + TILE_BASE_STEP));
  /* X keeps the carry of the addi.w: the moves after it leave X alone. */
  c->x = (uint8_t)(tile_base + TILE_BASE_STEP > 0xFFFF);
  object_slot_layer_write(object, START_LAYER);
  CHARGE(70 + 168 + 140 + 112 + 84);
  if (object_slot_frame_read(object) == 0) {
    CHARGE(70);
  } else {
    level_object_x_write(object, START_X);
    CHARGE(56 + 112);
  }
  object_slot_frame_write(object, 0);
  level_object_state_write(object, WALK_STATE);
  level_object_x_fraction_write(object, 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 112 + 112);

  SYNC(0x028F26);

  object = c->a[0];
  level_object_y_fraction_write(object, 0);
  wr32(object + object_slot_velocity_x, 0);
  state_timer_object_score_index_write(object, START_SCORE_INDEX);
  state_timer_object_resume_state_write(object, START_RESUME_STATE);
  level_object_substate_write(object, 0);
  routine_470_object_walk_speed_write(object, START_WALK_SPEED);
  wr16(object + object_slot_frame_timer, 0);
  uint16_t y = level_object_y_read(object);
  routine_470_object_unread_1_write(object, y);
  m68k_flags_move16(c, y);
  CHARGE(112 + 168 + 112 + 112 + 112 + 112 + 112 + 140 + 112);
  m68k_rts(c);
}
