#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_MASK 0x7F
#define SETTLED_STATE 8
#define SIGNAL_PENDING 1

void hand_03BE5E(struct cpu *c)
{
  SYNC(0x03BE5E);

  c->a[5] = (uint32_t)(int32_t)(int16_t)object_03f0_object_read();
  uint16_t state = level_object_state_read(c->a[5]) & STATE_MASK;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | state;
  m68k_flags_cmp8(c, SETTLED_STATE, (uint8_t)state, (uint8_t)(state - SETTLED_STATE));
  if (state == SETTLED_STATE) {
    CHARGE(84 + 84 + 56 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t signal = object_slot_signal_flags_read(c->a[5]);
  m68k_flags_move16(c, signal);
  if (signal == 0) {
    CHARGE(84 + 84 + 56 + 56 + 56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  c->d[0] = SIGNAL_PENDING;
  m68k_flags_move32(c, SIGNAL_PENDING);
  CHARGE(84 + 84 + 56 + 56 + 56 + 84 + 56 + 28 + 112);
  m68k_rts(c);
}
