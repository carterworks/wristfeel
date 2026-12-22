#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE_STEP 4
#define TILE_BASE 0x534
#define LAYER 1
#define BLINK_FRAMES 0x3C
#define FIRST_FRAME 0

void hand_050104(struct cpu *c)
{
  SYNC(0x050104);

  uint32_t object = c->a[0];
  uint8_t state = level_object_state_read(object);
  uint8_t next_state = (uint8_t)(state + NEXT_STATE_STEP);
  level_object_state_write(object, next_state);
  m68k_flags_add8(c, NEXT_STATE_STEP, state, next_state);
  object_slot_script_write(object, routine_3dc_sprite_script);
  object_slot_tile_base_write(object, TILE_BASE);
  object_slot_layer_write(object, LAYER);
  release_wait_object_blink_countdown_write(object, BLINK_FRAMES);
  m68k_flags_move16(c, BLINK_FRAMES);
  CHARGE(70 + 112 + 168 + 112 + 112 + 112);

  SYNC(0x0501CE);
  object_slot_frame_write(object, FIRST_FRAME);
  c->a[2] = (uint32_t)(int32_t)(int16_t)follower_object_leader_read(object);
  level_object_x_write(object, level_object_x_read(c->a[2]));
  uint16_t y = level_object_y_read(c->a[2]);
  level_object_y_write(object, y);
  m68k_flags_move16(c, y);
  CHARGE(112 + 84 + 140 + 140 + 112);
  m68k_rts(c);
}
