#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PATROL_TILE_BASE 0x60E2
#define HALF_WIDTH 8
#define BOX_TOP 0
#define BOX_BOTTOM 0x400
#define RESUME_STATE 0x18

void hand_024698(struct cpu *c)
{
  SYNC(0x024698);

  uint32_t object = c->a[0];
  wr32(object + object_slot_script, routine_40_patrol_sprite_script);
  wr16(object + object_slot_tile_base, PATROL_TILE_BASE);
  wr8(object + object_slot_frame, 0);
  wr16(object + object_slot_animation, 0);
  uint16_t x = rd16(object + object_slot_position_x);
  uint16_t left = (uint16_t)(x - HALF_WIDTH);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | left;
  m68k_flags_sub16(c, HALF_WIDTH, x, left);
  CHARGE(168 + 112 + 112 + 112 + 84 + 28);

  SYNC(0x0246B8);

  wr16(object + patrol_object_x_min, left);
  uint16_t right = (uint16_t)(left + 2 * HALF_WIDTH);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | right;
  wr16(object + patrol_object_x_max, right);
  wr16(object + patrol_object_y_min, BOX_TOP);
  wr16(object + patrol_object_y_max, BOX_BOTTOM);
  wr8(object + state_timer_object_resume_state, RESUME_STATE);
  /* X comes from the addi; the moves after it leave X alone. */
  m68k_flags_add16(c, 2 * HALF_WIDTH, left, right);
  m68k_flags_move8(c, RESUME_STATE);
  CHARGE(84 + 56 + 84 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
