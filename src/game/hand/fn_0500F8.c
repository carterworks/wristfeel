#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE_STEP 4

void hand_0500F8(struct cpu *c)
{
  SYNC(0x0500F8);

  uint8_t released = release_wait_flag_read();
  if (released == 0) {
    m68k_flags_logic8(c, released);
    CHARGE(70 + 84 + 70 + 112);
  } else {
    uint32_t object = c->a[0];
    uint8_t state = rd8(object + object_slot_state);
    uint8_t next_state = (uint8_t)(state + NEXT_STATE_STEP);
    wr8(object + object_slot_state, next_state);
    m68k_flags_add8(c, NEXT_STATE_STEP, state, next_state);
    CHARGE(70 + 84 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
