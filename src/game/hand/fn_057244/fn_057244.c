#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ROW_STEP 0x0400

void hand_057244(struct cpu *c)
{
  SYNC(0x057244);

  c->a[1] = (uint32_t)(int16_t)hud_tile_coord;
  uint16_t row = hud_tile_row_read();
  uint16_t advanced = (uint16_t)(row + ROW_STEP);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | advanced;
  m68k_flags_add16(c, ROW_STEP, row, advanced);

  if ((int16_t)advanced < 0) {
    CHARGE(56 + 84 + 56 + 70 + 112);
  } else {
    hud_tile_row_write(advanced);
    /* move.w sets N, Z, V and C but keeps the X of the addi.w. */
    m68k_flags_move16(c, advanced);
    CHARGE(56 + 84 + 56 + 56 + 84 + 112);
  }
  m68k_rts(c);
}
