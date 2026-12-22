#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_ENTRY 3
#define ENTRY_SHIFT 3

static uint32_t copy_long(struct cpu *c)
{
  uint32_t colours = rd32(c->a[2]);
  wr32(c->a[3], colours);
  c->a[2] += 4;
  c->a[3] += 4;
  return colours;
}

void hand_024F64(struct cpu *c)
{
  SYNC(0x024F64);

  uint16_t entry = rd8(c->a[0] + object_slot_signal_flags);
  CHARGE(28 + 84 + 56);
  if (entry > LAST_ENTRY) {
    entry = LAST_ENTRY;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  uint16_t entry_offset = (uint16_t)(entry << ENTRY_SHIFT);
  c->d[0] = entry_offset;
  /* The lsl.w shifts out only zero bits, so X and C end clear. */
  c->x = 0;
  c->a[2] = palette_line3_colour_7_10_by_signal_table + entry_offset;
  /* lea of an absolute short address sign-extends it, so a3 carries the high byte. */
  c->a[3] = (uint32_t)(int32_t)(int16_t)(palette_buffer + palette_buffer_layout_line3_colour7);

  copy_long(c);
  m68k_flags_move32(c, copy_long(c));
  CHARGE(42 + 42 + 84 + 56 + 140 + 140 + 112);
  m68k_rts(c);
}
