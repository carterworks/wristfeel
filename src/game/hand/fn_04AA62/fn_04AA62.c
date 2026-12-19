#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NO_ZONE 0
#define ZONE_TABLE_INDEX_BASE 8

static void return_inside(struct cpu *c, uint16_t inside)
{
  c->d[0] = inside;
  m68k_flags_move16(c, inside);
}

void hand_04AA62(struct cpu *c)
{
  SYNC(0x04AA62);

  uint32_t object = c->a[0];
  uint8_t x_column = rd8(object + level_object_x);
  uint8_t zone_entry = rd8(routine_11c_zone_by_x_table + x_column);
  c->d[1] = 0;
  CHARGE(28 + 28 + 84 + 98);
  if (zone_entry == NO_ZONE) {
    return_inside(c, 0);
    CHARGE(70 + 56 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t zone_offset = (uint8_t)(zone_entry - ZONE_TABLE_INDEX_BASE);
  c->d[0] = zone_offset;
  m68k_flags_sub8(c, ZONE_TABLE_INDEX_BASE, zone_entry, zone_offset);
  uint32_t zone = routine_11c_zone_table + zone_offset;
  c->a[1] = zone;
  routine_11c_object_zone_write(object, zone);
  uint16_t x = level_object_x_read(object);
  c->d[1] = x;
  uint16_t x_min = rd16(zone + routine_11c_zone_x_min);
  CHARGE(56 + 28 + 84 + 112 + 84 + 56);
  if ((int16_t)x < (int16_t)x_min) {
    return_inside(c, 0);
    CHARGE(70 + 56 + 112);
    m68k_rts(c);
    return;
  }
  m68k_flags_cmp16(c, x_min, x, (uint16_t)(x - x_min));
  CHARGE(56);

  SYNC(0x04AA82);

  uint16_t x_max = rd16(zone + routine_11c_zone_x_max);
  CHARGE(84);
  if ((int16_t)x > (int16_t)x_max) {
    return_inside(c, 0);
    CHARGE(70 + 56 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t y = level_object_y_read(object);
  c->d[1] = y;
  uint16_t y_min = rd16(zone + routine_11c_zone_y_min);
  CHARGE(56 + 84 + 84);
  if ((int16_t)y < (int16_t)y_min) {
    return_inside(c, 0);
    CHARGE(70 + 56 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t y_max = rd16(zone + routine_11c_zone_y_max);
  CHARGE(56 + 84);
  if ((int16_t)y > (int16_t)y_max) {
    return_inside(c, 0);
    CHARGE(70 + 56 + 112);
    m68k_rts(c);
    return;
  }
  return_inside(c, 1);
  CHARGE(56 + 56 + 112);
  m68k_rts(c);
}
