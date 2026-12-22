#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_LONG_INDEX 0x4E

void hand_05473C(struct cpu *c)
{
  SYNC(0x05473C);

  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)sprite_record_buffer;
  c->d[0] = 0;
  c->d[7] = (c->d[7] & 0xFFFF0000u) | LAST_LONG_INDEX;
  m68k_flags_move16(c, LAST_LONG_INDEX);
  CHARGE(56 + 28 + 56);

  for (;;) {
    SYNC(0x054746);
    wr32(c->a[1], 0);
    c->a[1] += 4;
    m68k_flags_move32(c, 0);
    uint16_t remaining = (uint16_t)(c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) break;
    CHARGE(84 + 70);
  }

  sprite_record_parity_write(0);
  CHARGE(84 + 98 + 112 + 112);
  m68k_rts(c);
}
