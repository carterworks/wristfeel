#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HIDDEN_FLAG 0x02
#define WHITE 0x0EEE

void hand_057D52(struct cpu *c)
{
  SYNC(0x057D52);

  uint32_t flags_address = c->a[0] + object_slot_flags;
  uint8_t flags = (uint8_t)(rd8(flags_address) & ~HIDDEN_FLAG);
  wr8(flags_address, flags);

  uint16_t colour = rd16(palette_buffer + palette_buffer_layout_line0_colour2);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | colour;
  m68k_flags_cmp16(c, WHITE, colour, (uint32_t)(colour - WHITE));

  if (colour == WHITE) {
    CHARGE(140 + 84 + 56 + 70 + 112);
  } else {
    wr8(flags_address, (uint8_t)(flags | HIDDEN_FLAG));
    /* bset reports the bit bclr has just cleared, so Z ends set. */
    c->z = 1;
    CHARGE(140 + 84 + 56 + 56 + 140 + 112);
  }
  m68k_rts(c);
}
