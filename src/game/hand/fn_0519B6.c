#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define NEXT_STATE_LAYER 1
#define MOVE_VELOCITY_X 0x400
#define MOVE_VELOCITY_Y 0x80

void hand_0519B6(struct cpu *c)
{
  SYNC(0x0519B6);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  uint8_t next_state = (uint8_t)(state + STATE_STEP);
  wr8(object + object_slot_state, next_state);
  m68k_flags_add8(c, STATE_STEP, state, next_state);

  object_slot_script_write(object, routine_670_sprite_script);
  wr8(object + object_slot_frame, 0);
  wr8(object + object_slot_layer, NEXT_STATE_LAYER);
  object_slot_velocity_x_write(object, MOVE_VELOCITY_X);
  object_slot_velocity_y_write(object, MOVE_VELOCITY_Y);
  m68k_flags_move16(c, MOVE_VELOCITY_Y);

  CHARGE(70 + 112 + 168 + 112 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
