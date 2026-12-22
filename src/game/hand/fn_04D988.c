#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define AWAITED_STATE 0x0D
#define STATE_STEP 4

void hand_04D988(struct cpu *c)
{
  SYNC(0x04D988);

  uint32_t current = (uint32_t)(int32_t)(int16_t)rd16(current_object);
  uint8_t current_state = level_object_state_read(current);
  c->a[1] = current;
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | current_state;

  if (current_state != AWAITED_STATE) {
    m68k_flags_cmp8(c, AWAITED_STATE, current_state, (uint8_t)(current_state - AWAITED_STATE));
    CHARGE(70 + 84 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t state = level_object_state_read(c->a[0]);
  uint8_t advanced = (uint8_t)(state + STATE_STEP);
  level_object_state_write(c->a[0], advanced);
  m68k_flags_add8(c, STATE_STEP, state, advanced);

  CHARGE(70 + 84 + 84 + 56 + 56 + 112 + 112);
  m68k_rts(c);
}
