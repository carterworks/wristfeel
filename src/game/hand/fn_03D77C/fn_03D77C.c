#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_DISTANCE 0x50
#define NEAR_STATE 0x0A

void hand_03D77C(struct cpu *c)
{
  SYNC(0x03D77C);

  uint16_t own_x = level_object_x_read(c->a[0]);
  uint16_t other_x = level_object_x_read(c->a[1]);
  uint16_t distance = (uint16_t)(own_x - other_x);
  c->d[5] = (c->d[5] & 0xFFFF0000u) | distance;

  if ((int16_t)distance > NEAR_DISTANCE) {
    m68k_flags_cmp16(c, NEAR_DISTANCE, distance, (uint16_t)(distance - NEAR_DISTANCE));
    CHARGE(84 + 84 + 56 + 70 + 112);
  } else {
    level_object_state_write(c->a[0], NEAR_STATE);
    /* The new return address makes the rts publish the position instead of returning to the caller. */
    wr32(c->a[7], object_pair_position_publish_addr);
    m68k_flags_move32(c, object_pair_position_publish_addr);
    CHARGE(84 + 84 + 56 + 56 + 112 + 140 + 112);
  }
  /* X keeps the borrow of the subtraction: the compare and the stores leave X alone. */
  c->x = (uint8_t)(own_x < other_x);
  m68k_rts(c);
}
