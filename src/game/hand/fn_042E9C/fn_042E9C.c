#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_X 0x80
#define NEAR_Y 0x40
#define FAR 1

static uint16_t distance(struct cpu *c, uint16_t from, uint16_t to)
{
  uint16_t difference = (uint16_t)(from - to);
  if ((int16_t)from >= (int16_t)to) {
    /* sub.w leaves its borrow in X. */
    c->x = (uint8_t)(from < to);
    CHARGE(70);
    return difference;
  }
  /* neg.w leaves X set unless the operand was zero, which it cannot be here. */
  c->x = 1;
  CHARGE(56 + 28);
  return (uint16_t)(0 - difference);
}

void hand_042E9C(struct cpu *c)
{
  SYNC(0x042E9C);

  uint32_t object = c->a[0];
  uint16_t player_x = player_object_layout_x_read(player_object);
  uint16_t player_y = player_object_layout_y_read(player_object);
  CHARGE(84 + 84 + 84);
  int far = 0;

  uint16_t dx = distance(c, player_x, rd16(object + routine_330_object_home_x));
  c->d[0] = (c->d[0] & 0xFFFF0000u) | dx;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | player_y;
  CHARGE(56);
  if ((int16_t)dx > NEAR_X) {
    far = 1;
    CHARGE(70);
  } else {
    CHARGE(56 + 84);
    uint16_t dy = distance(c, player_y, rd16(object + routine_330_object_home_y));
    c->d[1] = (c->d[1] & 0xFFFF0000u) | dy;
    CHARGE(56);
    if ((int16_t)dy > NEAR_Y) {
      far = 1;
      CHARGE(70);
    } else {
      CHARGE(56);
    }
  }

  if (far) {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | FAR;
    m68k_flags_move16(c, FAR);
  } else {
    c->d[0] &= 0xFFFFFF00u;
    m68k_flags_move8(c, 0);
  }
  CHARGE(56 + 112);
  m68k_rts(c);
}
