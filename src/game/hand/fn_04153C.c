#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DIAGONAL_SCALE 0xB5
#define DIAGONAL_SHIFT 8
#define START_ANGLE 0xC000

void hand_04153C(struct cpu *c)
{
  SYNC(0x04153C);

  int32_t radius = (int16_t)c->d[3];
  uint32_t scaled = (uint32_t)((radius * DIAGONAL_SCALE) >> DIAGONAL_SHIFT);
  uint16_t offset = (uint16_t)scaled;
  uint16_t centre_x = (uint16_t)c->d[5];
  uint16_t centre_y = (uint16_t)c->d[6];
  uint16_t moved_x = (uint16_t)(centre_x - offset);
  uint16_t moved_y = (uint16_t)(centre_y - offset);

  c->d[3] = scaled;
  c->d[5] = (c->d[5] & 0xFFFF0000u) | moved_x;
  c->d[6] = (c->d[6] & 0xFFFF0000u) | moved_y;
  orbit_object_layout_angle_write(c->a[0], START_ANGLE);

  /* X keeps the borrow of the centre y update: the angle store leaves X alone. */
  c->x = (uint8_t)(centre_y < offset);
  m68k_flags_move16(c, START_ANGLE);

  CHARGE(70 + (294 + 112) + (56 + 112) + 28 + 28 + 112 + 112);
  m68k_rts(c);
}
