#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PALETTE_LINE_BYTES 0x20

void hand_013D20(struct cpu *c)
{
  SYNC(0x013D20);

  uint32_t line = palette_buffer + PALETTE_LINE_BYTES;
  uint16_t wrapped = palette_line_layout_colour15_read(line);
  wr32(line + palette_line_layout_colour14, rd32(line + palette_line_layout_colour13));
  wr32(line + palette_line_layout_colour12, rd32(line + palette_line_layout_colour11));
  wr32(line + palette_line_layout_colour10, rd32(line + palette_line_layout_colour9));
  palette_line_layout_colour9_write(line, wrapped);

  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[0] = (uint32_t)(int32_t)(int16_t)line;
  c->d[6] = (c->d[6] & 0xFFFF0000u) | wrapped;
  m68k_flags_move16(c, wrapped);

  CHARGE(56 + 84 + 196 + 196 + 196 + 84 + 112);
  m68k_rts(c);
}
