#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SPEED_FLOOR 0x200
#define EXCESS_BAND_SHIFT 7
#define LAST_BAND 5

void hand_019D08(struct cpu *c)
{
  SYNC(0x019D08);

  uint16_t speed = player_object_layout_ground_speed_read(c->a[0]);
  m68k_flags_cmp16(c, SPEED_FLOOR, speed, (uint16_t)(speed - SPEED_FLOOR));
  if (speed <= SPEED_FLOOR) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t excess = (uint16_t)(speed - SPEED_FLOOR);
  uint16_t band = (uint16_t)(excess >> EXCESS_BAND_SHIFT);
  c->x = (uint8_t)((excess >> (EXCESS_BAND_SHIFT - 1)) & 1);
  int clocks = 0;
  clocks += 112 + 56 + 28 + 84 + 56 + 42 + 98 + 56;
  if (band <= LAST_BAND) {
    m68k_flags_cmp16(c, LAST_BAND, band, (uint16_t)(band - LAST_BAND));
    clocks += 70;
  } else {
    band = LAST_BAND;
    m68k_flags_move32(c, band);
    clocks += 56 + 28;
  }
  c->d[0] = band;
  CHARGE(clocks);
  SYNC(0x019D24);

  uint16_t table_offset = (uint16_t)(band + band);
  c->a[1] = ground_speed_slowdown_table;
  uint16_t step = (uint16_t)rd16(ground_speed_slowdown_table + table_offset);
  c->d[0] = step;
  uint16_t old_speed = player_object_layout_ground_speed_read(c->a[0]);
  uint16_t slowed = (uint16_t)(old_speed - step);
  player_object_layout_ground_speed_write(c->a[0], slowed);
  m68k_flags_sub16(c, step, old_speed, slowed);
  m68k_flags_cmp16(c, SPEED_FLOOR, slowed, (uint16_t)(slowed - SPEED_FLOOR));
  clocks = 28 + 84 + 98 + 112 + 112;
  if (slowed >= SPEED_FLOOR) {
    clocks += 70 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }

  player_object_layout_ground_speed_write(c->a[0], SPEED_FLOOR);
  m68k_flags_move16(c, SPEED_FLOOR);
  clocks += 56 + 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
