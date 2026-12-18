#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_SIGNALLED 0x0C

void hand_049DBA(struct cpu *c)
{
  SYNC(0x049DBA);

  uint32_t object = c->a[0];
  uint8_t high_signal = rd8(object + object_slot_signal_flags);
  if (high_signal != 0) {
    m68k_flags_logic8(c, high_signal);
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t signals = object_slot_signal_flags_read(object);
  if (signals == 0) {
    m68k_flags_logic16(c, signals);
    CHARGE(84 + 56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + object_slot_state, STATE_SIGNALLED);
  m68k_flags_move8(c, STATE_SIGNALLED);
  CHARGE(84 + 56 + 84 + 56 + 112 + 112);
  m68k_rts(c);
}
