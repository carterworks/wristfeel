#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LINE_3 3
#define LONGS_BEFORE_SYNC 3
#define LONGS_AFTER_SYNC 5

static void copy_longs(struct cpu *c, int count)
{
  for (int copied = 0; copied < count; copied++) {
    uint32_t colours = rd32(c->a[1]);
    wr32(c->a[2], colours);
    c->a[1] += 4;
    c->a[2] += 4;
    m68k_flags_move32(c, colours);
  }
  CHARGE(count * 140);
}

void hand_011B88(struct cpu *c)
{
  SYNC(0x011B88);

  c->a[1] = hint_palette_line3_table;
  uint16_t area = player_area_index_read();
  uint32_t signed_area = (uint32_t)(int32_t)(int16_t)area;
  uint8_t choice = rd8(hint_palette_line3_choice_by_area_table + signed_area);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | ((uint32_t)area & 0xFF00u) | choice;
  m68k_flags_move8(c, choice);
  CHARGE(84 + 84 + 98);
  if (choice != 0) {
    c->a[1] += palette_line_layout_size;
    CHARGE(56 + 84);
  } else {
    CHARGE(70);
  }
  /* lea of an absolute short address sign-extends it, so a2 carries the high byte. */
  c->a[2] = (uint32_t)(int32_t)(int16_t)(hint_palette_buffer + LINE_3 * palette_line_layout_size);
  CHARGE(56);
  copy_longs(c, LONGS_BEFORE_SYNC);

  SYNC(0x011BA6);
  copy_longs(c, LONGS_AFTER_SYNC);
  CHARGE(112);
  m68k_rts(c);
}
