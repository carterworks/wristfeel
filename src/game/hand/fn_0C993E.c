#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HOLD_BIT 0x10u
#define SUPPRESSED_BIT 0x04u

void hand_0C993E(struct cpu *c)
{
  SYNC(0x0C993E);

  uint8_t flags = sound_channel_flags_read(c->a[5]);
  /* btst leaves N, V and C alone and sets Z from the tested bit. */
  c->z = (uint8_t)((flags & HOLD_BIT) == 0);
  if (flags & HOLD_BIT) {
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  c->z = (uint8_t)((flags & SUPPRESSED_BIT) == 0);
  if (flags & SUPPRESSED_BIT) {
    CHARGE(84 + 56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(84 + 56 + 84 + 56);
  m68k_jump_to(c, 0x0C994A, 0x0C9948);
}
