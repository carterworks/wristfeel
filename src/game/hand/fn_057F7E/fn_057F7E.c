#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_STEP 4
#define DISMISS 0xFF
#define DISMISS_FRAMES 0x14

void hand_057F7E(struct cpu *c)
{
  SYNC(0x057F7E);

  uint8_t dismiss = level_scene_dismiss_flag_read();
  if ((int8_t)dismiss >= 0) {
    m68k_flags_logic8(c, dismiss);
    CHARGE(70 + 84 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  wr8(object + object_slot_state, (uint8_t)(state + STATE_STEP));
  level_scene_dismiss_flag_write(DISMISS);
  timed_object_layout_countdown_write(object, DISMISS_FRAMES);
  m68k_flags_move16(c, DISMISS_FRAMES);
  /* X survives from the state addq: the moves after it leave X alone. */
  c->x = (uint8_t)(state + STATE_STEP > 0xFF);
  CHARGE(70 + 84 + 70 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
