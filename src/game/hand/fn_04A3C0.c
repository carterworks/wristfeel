#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATUS_BIT_6 0x40
#define TILE_BASE_STEP 0x6000
#define LAYER 4
#define FIRST_FRAME 0
#define NEXT_STATE 4
#define FIRST_STEP 1
#define FIRST_PHASE 1

void hand_04A3C0(struct cpu *c)
{
  SYNC(0x04A3C0);

  uint32_t object = c->a[0];
  wr8(object + object_slot_status, (uint8_t)(rd8(object + object_slot_status) | STATUS_BIT_6));
  object_slot_script_write(object, routine_140_144_sprite_script);
  uint16_t tile_base = object_slot_tile_base_read(object);
  uint16_t shifted_tile_base = (uint16_t)(tile_base + TILE_BASE_STEP);
  object_slot_tile_base_write(object, shifted_tile_base);
  m68k_flags_add16(c, TILE_BASE_STEP, tile_base, shifted_tile_base);
  object_slot_layer_write(object, LAYER);
  object_slot_frame_write(object, FIRST_FRAME);
  m68k_flags_move8(c, FIRST_FRAME);
  CHARGE(140 + 168 + 140 + 112 + 112);

  SYNC(0x04A3E0);
  level_object_state_write(object, NEXT_STATE);
  object_slot_velocity_x_write(object, 0);
  object_slot_velocity_y_write(object, 0);
  object_slot_step_offset_write(object, FIRST_STEP);
  level_object_phase_write(object, FIRST_PHASE);
  object_slot_animation_write(object, 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 168 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
