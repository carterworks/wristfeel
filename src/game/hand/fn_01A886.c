#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SECTOR_SHIFT 5

void hand_01A886(struct cpu *c)
{
  SYNC(0x01A886);

  uint32_t object = c->a[0];
  c->a[2] = angle_hotspot_offset_table;
  uint8_t angle = rotating_object_angle_read(object);
  uint16_t row_offset = (uint16_t)((angle >> SECTOR_SHIFT) * 2);
  c->d[0] = row_offset;

  uint32_t row = angle_hotspot_offset_table + row_offset;
  uint16_t dx = (uint16_t)(int16_t)(int8_t)rd8(row + angle_offset_row_dx);
  uint16_t dy = (uint16_t)(int16_t)(int8_t)rd8(row + angle_offset_row_dy);
  uint16_t x = level_object_x_read(object);
  uint16_t hotspot_x = (uint16_t)(dx + x);
  uint16_t y = level_object_y_read(object);
  uint16_t hotspot_y = (uint16_t)(dy + y);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | hotspot_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | hotspot_y;
  /* X is the carry out of the last add.w, the y one. */
  c->x = ((uint32_t)dy + y) >> 16;

  object_hotspot_x_write(hotspot_x);
  object_hotspot_y_write(hotspot_y);
  m68k_flags_move16(c, hotspot_y);
  CHARGE(84 + 28 + 84 + 112 + 28 + 98 + 98 + 28 + 28 + 84 + 84 + 112 + 112 + 112);
  m68k_rts(c);
}
