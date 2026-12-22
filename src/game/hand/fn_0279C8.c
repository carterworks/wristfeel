#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_DISTANCE 0x40
#define HEIGHT_MARGIN 8
#define NEAR_STATE 0x34

void hand_0279C8(struct cpu *c)
{
  SYNC(0x0279C8);

  uint32_t object = c->a[0];
  /* lea of a short address: the register holds it sign-extended. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)player_object;
  uint16_t player_x = player_object_layout_x_read(player_object);
  uint16_t object_x = rd16(object + object_slot_position_x);
  uint16_t distance = (uint16_t)(player_x - object_x);
  m68k_flags_sub16(c, object_x, player_x, distance);
  int clocks = 56 + 84 + 84;
  if ((int16_t)player_x > (int16_t)object_x) {
    clocks += 70;
  } else {
    distance = (uint16_t)-distance;
    c->x = (uint8_t)(distance != 0);
    clocks += 56 + 28;
  }
  clocks += 56;

  if ((int16_t)distance > NEAR_DISTANCE) {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | distance;
    m68k_flags_cmp16(c, NEAR_DISTANCE, distance, (uint16_t)(distance - NEAR_DISTANCE));
    CHARGE(clocks + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t object_y = rd16(object + object_slot_position_y);
  uint16_t raised_y = (uint16_t)(object_y - HEIGHT_MARGIN);
  uint16_t player_y = player_object_layout_y_read(player_object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | raised_y;
  /* X comes from the subq that raised the y: cmp and move leave X alone. */
  c->x = (uint8_t)(object_y < HEIGHT_MARGIN);
  clocks += 56 + 84 + 28 + 84;
  if ((int16_t)raised_y > (int16_t)player_y) {
    m68k_flags_cmp16(c, player_y, raised_y, (uint16_t)(raised_y - player_y));
    CHARGE(clocks + 70 + 112);
  } else {
    wr8(object + object_slot_state, NEAR_STATE);
    m68k_flags_move8(c, NEAR_STATE);
    CHARGE(clocks + 56 + 112 + 112);
  }
  m68k_rts(c);
}
