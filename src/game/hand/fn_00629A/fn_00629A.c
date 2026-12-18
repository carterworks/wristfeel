#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_LONG_INDEX 0x1F

void hand_00629A(struct cpu *c)
{
  SYNC(0x00629A);

  c->d[0] = LAST_LONG_INDEX;
  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[0] = (uint32_t)(int32_t)(int16_t)hint_palette_buffer;
  c->a[1] = (uint32_t)(int32_t)(int16_t)hint_palette_saved_copy;
  m68k_flags_move32(c, LAST_LONG_INDEX);
  CHARGE(28 + 56 + 56);

  for (;;) {
    SYNC(0x0062A4);
    wr32(c->a[1], rd32(c->a[0]));
    c->a[1] += 4;
    wr32(c->a[0], 0);
    c->a[0] += 4;
    m68k_flags_move32(c, 0);
    uint16_t remaining = (uint16_t)(c->d[0] - 1);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) break;
    CHARGE(140 + 140 + 70);
  }

  CHARGE(140 + 140 + 98 + 112);
  m68k_rts(c);
}
