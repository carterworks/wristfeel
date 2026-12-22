#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_DISTANCE 0xC0
#define PLAYER_STATE_MASK 0x7F
#define WATCHED_PLAYER_STATE 3
#define AIRBORNE 0x02
#define NEAR_STATE 8

void hand_03D74A(struct cpu *c)
{
  SYNC(0x03D74A);

  uint32_t player = c->a[1];
  uint16_t own_x = level_object_x_read(c->a[0]);
  uint16_t other_x = level_object_x_read(player);
  uint16_t distance = (uint16_t)(own_x - other_x);
  c->d[5] = (c->d[5] & 0xFFFF0000u) | distance;
  CHARGE(84 + 84 + 56);

  if ((int16_t)distance >= NEAR_DISTANCE) {
    m68k_flags_cmp16(c, NEAR_DISTANCE, distance, (uint16_t)(distance - NEAR_DISTANCE));
    CHARGE(70);
  } else {
    CHARGE(56 + 84 + 56 + 56);
    uint8_t player_state = (uint8_t)(rd8(player + player_object_layout_state) & PLAYER_STATE_MASK);
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | player_state;
    m68k_flags_cmp8(c, WATCHED_PLAYER_STATE, player_state,
                    (uint8_t)(player_state - WATCHED_PLAYER_STATE));
    if (player_state != WATCHED_PLAYER_STATE) {
      CHARGE(70);
    } else {
      CHARGE(56 + 112);
      uint8_t motion = rd8(player + player_object_layout_motion_flags);
      c->z = (uint8_t)((motion & AIRBORNE) == 0);
      if (!(motion & AIRBORNE)) {
        CHARGE(70);
      } else {
        level_object_state_write(c->a[0], NEAR_STATE);
        /* The new return address makes the rts publish the position instead of returning to the caller. */
        wr32(c->a[7], object_pair_position_publish_addr);
        m68k_flags_move32(c, object_pair_position_publish_addr);
        CHARGE(56 + 112 + 140);
      }
    }
  }
  /* X keeps the borrow of the subtraction: the compares, the btst and the stores leave X alone. */
  c->x = (uint8_t)(own_x < other_x);
  CHARGE(112);
  m68k_rts(c);
}
