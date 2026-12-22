#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_03604A(struct cpu *c)
{
  SYNC(0x03604A);

  uint8_t state = (uint8_t)c->d[0];
  uint32_t companion = (uint32_t)(int32_t)(int16_t)companion_object_read();
  wr8(companion + object_slot_state, state);
  uint32_t shared_state = (uint32_t)state << 16;
  companion_shared_state_write(shared_state);

  c->a[5] = companion;
  c->d[0] = shared_state;
  m68k_flags_move32(c, shared_state);
  CHARGE(84 + 84 + 112 + 28 + 112 + 112);
  m68k_rts(c);
}
