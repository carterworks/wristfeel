#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FRAME_PHASE_MASK 0x0F
#define HIDDEN_BIT 0x02

void hand_042E4E(struct cpu *c)
{
  SYNC(0x042E4E);

  uint16_t phase = frame_counter_read() & FRAME_PHASE_MASK;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | phase;
  m68k_flags_logic16(c, phase);
  if (phase != 0) {
    CHARGE(84 + 56 + 70 + 112);
  } else {
    uint32_t object = c->a[0];
    uint8_t flags = object_slot_flags_read(object);
    object_slot_flags_write(object, (uint8_t)(flags ^ HIDDEN_BIT));
    c->z = (uint8_t)((flags & HIDDEN_BIT) == 0);
    CHARGE(84 + 56 + 56 + 140 + 112);
  }
  m68k_rts(c);
}
