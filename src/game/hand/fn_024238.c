#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HIDDEN_BIT 0x02
#define TILE_BASE_STEP 0x6000
#define LAYER 2
#define FIRST_STATE 4
#define RESUME_STATE 0x14
#define SCORE_INDEX 2

void hand_024238(struct cpu *c)
{
  SYNC(0x024238);

  uint32_t object = c->a[0];
  object_slot_script_write(object, routine_420_sprite_script);
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, flags & (uint8_t)~HIDDEN_BIT);
  uint16_t tile_base = object_slot_tile_base_read(object);
  uint16_t moved_tile_base = (uint16_t)(tile_base + TILE_BASE_STEP);
  object_slot_tile_base_write(object, moved_tile_base);
  /* X is the carry out of addi.w; the moves after it leave X alone. */
  c->x = ((uint32_t)tile_base + TILE_BASE_STEP) >> 16;
  routine_420_object_frame_count_write(object, 0);
  object_slot_layer_write(object, LAYER);
  wr8(object + object_slot_state, FIRST_STATE);
  m68k_flags_move8(c, FIRST_STATE);
  CHARGE(70 + 168 + 140 + 140 + 112 + 112 + 112);

  SYNC(0x02439A);
  routine_420_object_resume_state_write(object, RESUME_STATE);
  routine_420_object_score_index_write(object, SCORE_INDEX);
  routine_420_object_home_x_write(object, level_object_x_read(object));
  routine_420_object_home_y_write(object, level_object_y_read(object));
  routine_420_object_frame_step_write(object, 0);
  uint16_t saved_tile_base = object_slot_tile_base_read(object);
  routine_420_object_saved_tile_base_write(object, saved_tile_base);
  m68k_flags_move16(c, saved_tile_base);
  CHARGE(112 + 112 + 140 + 140 + 112 + 140 + 112);
  m68k_rts(c);
}
