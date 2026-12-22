#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TICK_MASK 0xFFF
#define STATE_STEP 4

void hand_042D1C(struct cpu *c)
{
  SYNC(0x042D1C);

  uint8_t latch = level_event_latch_read();
  if (latch == 0) {
    m68k_flags_logic8(c, latch);
    CHARGE(70 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t tick = (uint16_t)(frame_counter_read() & TICK_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | tick;
  if (tick != 0) {
    m68k_flags_logic16(c, tick);
    CHARGE(70 + 84 + 56 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + object_slot_state);
  uint8_t next_state = (uint8_t)(state + STATE_STEP);
  wr8(object + object_slot_state, next_state);
  m68k_flags_add8(c, STATE_STEP, state, next_state);
  CHARGE(70 + 84 + 56 + 84 + 56 + 56 + 112 + 112);
  m68k_rts(c);
}
