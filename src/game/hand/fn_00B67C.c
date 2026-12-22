#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LONGS_PER_HALF 4
#define LINE_3 3

static void copy_longs(struct cpu *c)
{
  for (int copied = 0; copied < LONGS_PER_HALF; copied++) {
    uint32_t colours = rd32(c->a[0]);
    wr32(c->a[1], colours);
    c->a[0] += 4;
    c->a[1] += 4;
    m68k_flags_move32(c, colours);
  }
  CHARGE(LONGS_PER_HALF * 140);
}

void hand_00B67C(struct cpu *c)
{
  SYNC(0x00B67C);

  c->a[0] = palette_line3_initial_table;
  /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)(palette_buffer + LINE_3 * palette_line_layout_size);
  CHARGE(84 + 56);
  copy_longs(c);

  SYNC(0x00B68E);
  copy_longs(c);
  CHARGE(112);
  m68k_rts(c);
}
