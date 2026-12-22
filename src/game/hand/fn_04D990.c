#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COORD_STEP 8
#define TILE_ROW_HEIGHT 0x18
#define STATE_COUNTDOWN_DONE 0x34

void hand_04D990(struct cpu *c)
{
  SYNC(0x04D990);

  uint16_t old_coord = (uint16_t)rd16(hud_tile_coord);
  uint16_t coord = (uint16_t)(old_coord - COORD_STEP);
  wr16(hud_tile_coord, coord);
  uint16_t distance = (uint16_t)-coord;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance;
  m68k_flags_sub16(c, coord, 0, distance);
  CHARGE(70 + 84 + 28 + 84 + 28);
  SYNC(0x04DFBC);

  uint32_t dividend = c->d[0];
  unsigned divide = m68k_divu_cycles(dividend, TILE_ROW_HEIGHT);
  uint32_t row = dividend / TILE_ROW_HEIGHT;
  if (row <= 0xFFFFu) {
    c->d[0] = row | ((dividend % TILE_ROW_HEIGHT) << 16);
    m68k_flags_move16(c, row);
    m68k_refresh_skip(c, 7 * (int64_t)divide);
  } else {
    c->v = 1;
  }
  CHARGE(28 + 7 * divide);
  SYNC(0x04DFC0);

  uint16_t stored_row = (uint16_t)c->d[0];
  wr16(hud_tile_row, stored_row);
  wr16(hud_tile_row_shadow, stored_row);

  uint16_t countdown = (uint16_t)timed_object_layout_countdown_read(c->a[0]);
  uint16_t remaining = (uint16_t)(countdown - 1);
  timed_object_layout_countdown_write(c->a[0], remaining);
  m68k_flags_sub16(c, 1, countdown, remaining);
  CHARGE(84 + 84 + 112);
  if ((int16_t)remaining >= 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  level_object_state_write(c->a[0], STATE_COUNTDOWN_DONE);
  m68k_flags_move8(c, STATE_COUNTDOWN_DONE);
  CHARGE(56 + 112 + 112);
  m68k_rts(c);
}
