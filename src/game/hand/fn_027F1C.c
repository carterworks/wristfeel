#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LOWEST_PLAYER_Y 0xE0
#define NEAR_DISTANCE 0x40
#define NEAR_STATE 8

void hand_027F1C(struct cpu *c)
{
  SYNC(0x027F1C);

  uint32_t object = c->a[0];
  /* lea of a short address: the register holds it sign-extended. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)player_object;
  uint16_t player_y = player_object_layout_y_read(player_object);
  if ((int16_t)player_y > LOWEST_PLAYER_Y) {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | player_y;
    m68k_flags_cmp16(c, LOWEST_PLAYER_Y, player_y, (uint16_t)(player_y - LOWEST_PLAYER_Y));
    CHARGE(70 + 56 + 84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t player_x = player_object_layout_x_read(player_object);
  uint16_t object_x = rd16(object + object_slot_position_x);
  uint16_t distance = (uint16_t)(player_x - object_x);
  int clocks = 0;
  clocks += 70 + 56 + 84 + 56 + 56 + 84 + 84;
  /* X comes from the sub, or from the neg when the difference is negated; cmp and move leave it. */
  m68k_flags_sub16(c, object_x, player_x, distance);
  if ((int16_t)player_x < (int16_t)object_x) {
    distance = (uint16_t)-distance;
    c->x = (uint8_t)(distance != 0);
    clocks += 56 + 28;
  } else {
    clocks += 70;
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance;
  clocks += 56;

  if ((int16_t)distance > NEAR_DISTANCE) {
    m68k_flags_cmp16(c, NEAR_DISTANCE, distance, (uint16_t)(distance - NEAR_DISTANCE));
    clocks += 70 + 112;
    CHARGE(clocks);
  } else {
    wr8(object + object_slot_state, NEAR_STATE);
    m68k_flags_move8(c, NEAR_STATE);
    clocks += 56 + 112 + 112;
    CHARGE(clocks);
  }
  m68k_rts(c);
}
