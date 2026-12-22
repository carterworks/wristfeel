#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE_STEP 4

void hand_05B716(struct cpu *c)
{
  SYNC(0x05B716);

  uint32_t object = c->a[0];
  c->a[2] = (uint32_t)(int32_t)(int16_t)spawner_object_trigger_pointer_read(object);
  uint8_t trigger = rd8(c->a[2]);
  if (trigger == 0) {
    m68k_flags_move8(c, trigger);
    CHARGE(70 + 84 + 56 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t state = level_object_state_read(object);
  uint8_t next_state = (uint8_t)(state + NEXT_STATE_STEP);
  level_object_state_write(object, next_state);
  m68k_flags_add8(c, NEXT_STATE_STEP, state, next_state);
  spawner_object_spawn_count_write(object, 0);
  spawner_object_spawn_delay_write(object, 0);
  m68k_flags_move16(c, 0);
  CHARGE(70 + 84 + 56 + 70 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
