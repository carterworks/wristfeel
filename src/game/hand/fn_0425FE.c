#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_LONG_PAIR_INDEX 0x7D
#define LAYOUT_ENTRY_STRIDE 0x1A
#define SPAWN_STATE_STRIDE 4

void hand_0425FE(struct cpu *c)
{
  SYNC(0x0425FE);

  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[0] = (uint32_t)(int32_t)(int16_t)level_object_spawn_state;
  c->d[0] = 0;
  c->d[7] = (c->d[7] & 0xFFFF0000u) | LAST_LONG_PAIR_INDEX;
  m68k_flags_move16(c, LAST_LONG_PAIR_INDEX);
  CHARGE(56 + 28 + 56);

  for (;;) {
    SYNC(0x042608);
    wr32(c->a[0], 0);
    c->a[0] += 4;
    wr32(c->a[0], 0);
    c->a[0] += 4;
    m68k_flags_move32(c, 0);
    uint16_t remaining = (uint16_t)(c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) {
      CHARGE(84 + 84 + 98);
      break;
    }
    CHARGE(84 + 84 + 70);
  }

  c->a[0] = (uint32_t)(int32_t)(int16_t)level_object_spawn_state;
  CHARGE(56);

  for (;;) {
    SYNC(0x042614);
    uint16_t initial_state = rd16(c->a[3] + level_layout_entry_initial_spawn_state);
    wr16(c->a[0], initial_state);
    c->a[0] += SPAWN_STATE_STRIDE;
    c->a[3] += LAYOUT_ENTRY_STRIDE;
    uint16_t next_routine = rd16(c->a[3] + level_layout_entry_routine);
    m68k_flags_move16(c, next_routine);
    if (next_routine == 0) {
      CHARGE(112 + 56 + 56 + 56 + 56 + 112);
      break;
    }
    CHARGE(112 + 56 + 56 + 56 + 70);
  }
  m68k_rts(c);
}
