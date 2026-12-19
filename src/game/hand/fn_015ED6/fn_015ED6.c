#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_HOTSPOT_ANIMATION 0x47
#define MIRROR_BIT 0x80

void hand_015ED6(struct cpu *c)
{
  SYNC(0x015ED6);

  uint32_t object = c->a[0];
  c->a[1] = object_hotspot_table;
  uint16_t animation = player_object_layout_animation_id_read(object);
  uint16_t index = (uint16_t)(animation - FIRST_HOTSPOT_ANIMATION);
  uint16_t row_offset = (uint16_t)(index + index);
  c->d[0] = row_offset;

  uint32_t row = object_hotspot_table + (uint32_t)(int16_t)row_offset;
  uint16_t dx = (uint16_t)(int16_t)(int8_t)rd8(row + angle_offset_row_dx);
  uint16_t dy = (uint16_t)(int16_t)(int8_t)rd8(row + angle_offset_row_dy);
  m68k_flags_logic16(c, dy);
  uint8_t flags = object_slot_flags_read(object);
  c->z = (uint8_t)((flags & MIRROR_BIT) == 0);
  /* X is the carry out of add.w d0,d0, unless neg.w runs and leaves its own. */
  c->x = index >> 15;
  int clocks = 0;
  clocks += 84 + 28 + 84 + 56 + 28 + 28 + 28 + 98 + 98 + 28 + 28 + 112;
  if (flags & MIRROR_BIT) {
    uint16_t mirrored = (uint16_t)(0 - dx);
    m68k_flags_sub16(c, dx, 0, mirrored);
    dx = mirrored;
    clocks += 56 + 28;
  } else {
    clocks += 70;
  }
  c->d[1] = dx;
  c->d[2] = dy;
  CHARGE(clocks);

  SYNC(0x015F02);
  uint16_t x = level_object_x_read(object);
  uint16_t hotspot_x = (uint16_t)(dx + x);
  uint16_t y = level_object_y_read(object);
  uint16_t hotspot_y = (uint16_t)(dy + y);
  c->d[1] = hotspot_x;
  c->d[2] = hotspot_y;
  /* X is the carry out of the last add.w, the y one. */
  c->x = ((uint32_t)dy + y) >> 16;
  object_hotspot_x_write(hotspot_x);
  object_hotspot_y_write(hotspot_y);
  m68k_flags_move16(c, hotspot_y);
  CHARGE(84 + 84 + 112 + 112 + 112);
  m68k_rts(c);
}
