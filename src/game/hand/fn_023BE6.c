#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TRIGGER_CAMERA_X 0x1000
#define STATE_TRIGGERED 0x04

void hand_023BE6(struct cpu *c)
{
  SYNC(0x023BE6);

  c->a[1] = (uint32_t)(int16_t)camera_x;
  uint16_t view_left = rd16(camera_x);

  if ((int16_t)view_left < TRIGGER_CAMERA_X) {
    m68k_flags_cmp16(c, TRIGGER_CAMERA_X, view_left, (uint32_t)(view_left - TRIGGER_CAMERA_X));
    CHARGE(70 + 56 + 84 + 70 + 112);
  } else {
    wr8(c->a[0] + object_slot_state, STATE_TRIGGERED);
    m68k_flags_move8(c, STATE_TRIGGERED);
    CHARGE(70 + 56 + 84 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
