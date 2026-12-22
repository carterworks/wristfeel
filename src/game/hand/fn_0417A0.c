#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TOUCH_BIT_6 0x40
#define ALL_PHASE_BITS 0x0F

void hand_0417A0(struct cpu *c)
{
  SYNC(0x0417A0);

  uint32_t object = c->a[0];
  uint8_t countdown = rd8(object + level_object_contact_countdown);
  uint8_t remaining = (uint8_t)(countdown - 1);
  wr8(object + level_object_contact_countdown, remaining);
  m68k_flags_sub8(c, 1, countdown, remaining);
  if ((int8_t)countdown > 1) {
    CHARGE(70 + 112 + 56 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + level_object_contact_countdown, 0);
  wr8(object + level_object_phase, 0);
  if ((rd8(object + level_object_touch_flags) & TOUCH_BIT_6) == 0) {
    m68k_flags_move8(c, 0);
    CHARGE(70 + 112 + 70 + 112 + 112 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + level_object_phase, ALL_PHASE_BITS);
  m68k_flags_move8(c, ALL_PHASE_BITS);
  CHARGE(70 + 112 + 70 + 112 + 112 + 112 + 56 + 112 + 112);
  m68k_rts(c);
}
