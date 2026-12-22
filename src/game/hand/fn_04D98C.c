#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COORD_STEP 8
#define TILE_ROW_HEIGHT 0x18
#define CURRENT_OBJECT_READY_STATE 6
#define WAIT_FRAMES 0x3C
#define STATE_STEP 4
#define ROW_PENDING 0xFFFF

void hand_04D98C(struct cpu *c)
{
  SYNC(0x04D98C);

  uint16_t pending = hud_row_pending_read();
  m68k_flags_move16(c, pending);
  if ((int16_t)pending < 0) {
    /* movea.w sign-extends the stored word address, so a1 carries the high byte. */
    c->a[1] = (uint32_t)(int32_t)(int16_t)current_object_read();
    uint8_t state = level_object_state_read(c->a[1]);
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | state;
    m68k_flags_cmp8(c, CURRENT_OBJECT_READY_STATE, state,
                    (uint8_t)(state - CURRENT_OBJECT_READY_STATE));
    int clocks = 0;
    clocks += 70 + 84 + 56 + 84 + 84 + 56;
    if (state != CURRENT_OBJECT_READY_STATE) {
      clocks += 70 + 112;
      CHARGE(clocks);
      m68k_rts(c);
      return;
    }
    hud_row_pending_write(0);
    timed_object_layout_countdown_write(c->a[0], WAIT_FRAMES);
    uint8_t own_state = level_object_state_read(c->a[0]);
    uint8_t next_state = (uint8_t)(own_state + STATE_STEP);
    level_object_state_write(c->a[0], next_state);
    m68k_flags_add8(c, STATE_STEP, own_state, next_state);
    clocks += 56 + 112 + 112 + 112 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }

  uint16_t old_coord = hud_tile_coord_read();
  uint16_t coord = (uint16_t)(old_coord + COORD_STEP);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | coord;
  m68k_flags_add16(c, COORD_STEP, old_coord, coord);
  if ((int16_t)coord >= 0) {
    hud_tile_coord_write(0);
    hud_tile_row_write(0);
    hud_tile_row_shadow_write(0);
    hud_row_pending_write(ROW_PENDING);
    m68k_flags_move16(c, ROW_PENDING);
    CHARGE(70 + 84 + 70 + 84 + 28 + 70 + 112 + 112 + 112 + 112 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70 + 84 + 70 + 84 + 28 + 56);

  SYNC(0x04DF82);
  hud_tile_coord_write(coord);
  uint16_t distance = (uint16_t)-coord;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance;
  m68k_flags_sub16(c, coord, 0, distance);
  uint32_t dividend = c->d[0];
  unsigned divide = m68k_divu_cycles(dividend, TILE_ROW_HEIGHT);
  uint32_t row = dividend / TILE_ROW_HEIGHT;
  if (row <= 0xFFFFu) {
    c->d[0] = row | ((dividend % TILE_ROW_HEIGHT) << 16);
    m68k_flags_move16(c, row);
    m68k_refresh_skip(c, 84 + 28 + 7 * (int64_t)divide);
  } else {
    c->v = 1;
  }
  CHARGE(84 + 28 + 28 + 7 * divide);

  SYNC(0x04DF8C);
  uint16_t stored_row = (uint16_t)c->d[0];
  hud_tile_row_write(stored_row);
  hud_tile_row_shadow_write(stored_row);
  m68k_flags_move16(c, stored_row);
  CHARGE(84 + 84 + 112);
  m68k_rts(c);
}
