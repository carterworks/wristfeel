#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_DISTANCE 0x40
#define NEAR_MIN_FRAMES 0x10
#define MIN_FRAMES 0xC0
#define NEXT_STATE 0x0C

void hand_023834(struct cpu *c)
{
  SYNC(0x023834);

  uint32_t object = c->a[0];
  /* lea of a short address: the register holds it sign-extended. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)player_object;
  uint16_t player_x = rd16(c->a[1] + object_slot_position_x);
  uint16_t object_x = rd16(object + object_slot_position_x);
  uint16_t distance = (uint16_t)(player_x - object_x);
  CHARGE(56 + 84 + 84);
  /* X comes from the sub, or from the neg when the difference is negated; cmp and move leave it. */
  m68k_flags_sub16(c, object_x, player_x, distance);
  if ((int16_t)player_x < (int16_t)object_x) {
    distance = (uint16_t)-distance;
    c->x = (uint8_t)(distance != 0);
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance;
  CHARGE(56);

  uint16_t frames = rd16(object + state_timer_object_state_frames);
  if ((int16_t)distance > NEAR_DISTANCE) {
    CHARGE(70);
  } else {
    CHARGE(56 + 112);
    if ((int16_t)frames < NEAR_MIN_FRAMES) {
      m68k_flags_cmp16(c, NEAR_MIN_FRAMES, frames, (uint16_t)(frames - NEAR_MIN_FRAMES));
      CHARGE(70 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(56);
  }

  CHARGE(112);
  if ((int16_t)frames < MIN_FRAMES) {
    m68k_flags_cmp16(c, MIN_FRAMES, frames, (uint16_t)(frames - MIN_FRAMES));
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  wr8(object + object_slot_state, NEXT_STATE);
  m68k_flags_move8(c, NEXT_STATE);
  CHARGE(56 + 112 + 112);
  m68k_rts(c);
}
