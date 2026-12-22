#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PLAYER_X_LIMIT 0x2C0
#define HOLDING_PLAYER_STATE 8
#define PAD_OVERRIDE_ON 1

void hand_03EEE4(struct cpu *c)
{
  SYNC(0x03EEE4);

  /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)player_object;
  uint16_t player_x = player_object_layout_x_read(c->a[1]);
  uint16_t difference = (uint16_t)(player_x - PLAYER_X_LIMIT);
  m68k_flags_cmp16(c, PLAYER_X_LIMIT, player_x, difference);
  if ((int16_t)player_x < PLAYER_X_LIMIT) {
    CHARGE(70 + 56 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  level_object_state_write(c->a[0], HOLDING_PLAYER_STATE);
  player_object_layout_x_write(c->a[1], PLAYER_X_LIMIT);
  object_slot_velocity_x_write(c->a[1], 0);
  object_slot_velocity_y_write(c->a[1], 0);
  pad_override_flag_write(PAD_OVERRIDE_ON);
  m68k_flags_move8(c, PAD_OVERRIDE_ON);
  CHARGE(70 + 56 + 112 + 56 + 112 + 112 + 168 + 112 + 112);
  m68k_rts(c);
}
