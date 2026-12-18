#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TRIGGER_X 0x60
#define STATE_STEP 4
#define WAIT_FRAMES 0x78
#define HELD_CONTROL_MODE 1

void hand_04D958(struct cpu *c)
{
  SYNC(0x04D958);

  uint16_t player_x = player_object_layout_x_read(player_object);

  if ((int16_t)player_x < TRIGGER_X) {
    m68k_flags_cmp16(c, TRIGGER_X, player_x, (uint16_t)(player_x - TRIGGER_X));
    CHARGE(70 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t object = c->a[0];
  uint8_t state = level_object_state_read(object);
  uint8_t advanced = (uint8_t)(state + STATE_STEP);
  level_object_state_write(object, advanced);
  timed_object_layout_countdown_write(object, WAIT_FRAMES);
  player_control_mode_write(HELD_CONTROL_MODE);

  m68k_flags_move8(c, HELD_CONTROL_MODE);
  /* X keeps the carry of the state step: the stores after it leave X alone. */
  c->x = (uint8_t)(advanced < state);

  CHARGE(70 + 112 + 56 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
