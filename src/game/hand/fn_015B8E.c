#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_SLOT_INDEX 5

void hand_015B8E(struct cpu *c)
{
  SYNC(0x015B8E);

  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)level_object_slots;
  c->d[7] = LAST_SLOT_INDEX;
  c->d[0] = 0;
  m68k_flags_move32(c, 0);
  CHARGE(56 + 28 + 28);

  for (;;) {
    SYNC(0x015B96);
    level_object_handler_write(c->a[1], 0);
    c->a[1] += level_object_size;
    uint16_t remaining = (uint16_t)(c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) break;
    CHARGE(56 + 56 + 70);
  }

  CHARGE(56 + 56 + 98 + 112);
  m68k_rts(c);
}
