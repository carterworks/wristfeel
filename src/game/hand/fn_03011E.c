#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CARRIED_OFFSET_LEFT 4
#define CARRIED_OFFSET_UP 0x16

void hand_03011E(struct cpu *c)
{
  SYNC(0x03011E);

  uint32_t carrier = c->a[0];
  uint16_t carried = carrier_object_carried_object_read(carrier);
  m68k_flags_move16(c, carried);
  if (carried == 0) {
    CHARGE(84 + 56 + 112);
    m68k_rts(c);
    return;
  }

  c->a[1] = (uint32_t)(int32_t)(int16_t)carried;
  level_object_x_write(c->a[1], level_object_x_read(carrier));
  level_object_y_write(c->a[1], level_object_y_read(carrier));

  uint16_t x = level_object_x_read(c->a[1]);
  uint16_t placed_x = (uint16_t)(x - CARRIED_OFFSET_LEFT);
  level_object_x_write(c->a[1], placed_x);
  uint16_t y = level_object_y_read(c->a[1]);
  uint16_t placed_y = (uint16_t)(y - CARRIED_OFFSET_UP);
  level_object_y_write(c->a[1], placed_y);
  m68k_flags_sub16(c, CARRIED_OFFSET_UP, y, placed_y);

  CHARGE(84 + 70 + 84 + 140 + 140 + 112 + 140 + 112);
  m68k_rts(c);
}
