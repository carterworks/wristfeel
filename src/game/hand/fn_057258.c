#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_057258(struct cpu *c)
{
  SYNC(0x057258);

  c->a[1] = (uint32_t)(int16_t)hud_tile_coord;
  uint16_t row = hud_tile_row_read();
  uint16_t updated = (uint16_t)(row - 0x100);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | updated;

  if ((int16_t)updated <= 0x1000) {
    m68k_flags_cmp16(c, 0x1000, updated, (uint16_t)(updated - 0x1000));
    /* X survives from the subi.w because cmp.w does not set it. */
    c->x = (uint8_t)(row < 0x100);
    CHARGE(56 + 84 + 56 + 56 + 70 + 112);
  } else {
    hud_tile_row_write(updated);
    m68k_flags_move16(c, updated);
    /* X survives from the subi.w because move.w does not set it. */
    c->x = (uint8_t)(row < 0x100);
    CHARGE(56 + 84 + 56 + 56 + 56 + 84 + 112);
  }
  m68k_rts(c);
}
