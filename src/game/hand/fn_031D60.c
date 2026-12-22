#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_031D60(struct cpu *c)
{
  SYNC(0x031D60);

  uint32_t entry_offset = (uint32_t)rd8(c->a[0] + object_slot_signal_flags) * 4;
  c->d[0] = entry_offset;
  c->a[2] = palette_line3_colour_7_10_table + entry_offset;
  c->a[3] = (uint32_t)(int16_t)(palette_buffer + palette_buffer_layout_line3_colour7);

  wr16(c->a[3], rd16(c->a[2]));
  c->a[2] += 2;
  uint16_t colour10 = rd16(c->a[2]);
  c->a[2] += 2;
  wr16(c->a[3] + (palette_buffer_layout_line3_colour10 - palette_buffer_layout_line3_colour7),
       colour10);

  m68k_flags_move16(c, colour10);
  /* X comes from lsl.w #2 of a byte, which shifts no set bit out. */
  c->x = 0;

  CHARGE(28 + 84 + 42 + 28 + 84 + 56 + 84 + 112 + 112);
  m68k_rts(c);
}
