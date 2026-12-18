#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_MOVING_RIGHT 2
#define STATE_MOVING_LEFT 1

void hand_02B71C(struct cpu *c)
{
  SYNC(0x02B71C);

  uint32_t object = c->a[0];
  uint16_t delay = object_slot_delay_frames_read(object);
  uint16_t remaining = (uint16_t)(delay - 1);
  object_slot_delay_frames_write(object, remaining);
  m68k_flags_sub16(c, 1, delay, remaining);

  if (remaining != 0) {
    CHARGE(70 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + object_slot_state, STATE_MOVING_RIGHT);
  uint16_t velocity_x = object_slot_velocity_x_read(object);
  m68k_flags_logic16(c, velocity_x);
  if (!(velocity_x & 0x8000)) {
    CHARGE(70 + 112 + 84 + 112 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + object_slot_state, STATE_MOVING_LEFT);
  m68k_flags_move8(c, STATE_MOVING_LEFT);
  CHARGE(70 + 112 + 84 + 112 + 84 + 56 + 112 + 112);
  m68k_rts(c);
}
