#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRROR_BIT 0x80
#define UNMIRRORED_MASK 0x7F
#define REACH_X 0x60
#define REACH_ABOVE 0x80
#define NEXT_STATE_STEP 4

void hand_028360(struct cpu *c)
{
  SYNC(0x028360);
  uint32_t self = c->a[0];
  uint32_t player = (uint32_t)(int32_t)(int16_t)player_object;
  c->a[1] = player;
  uint8_t flags = (uint8_t)(level_object_flags_read(self) & UNMIRRORED_MASK);
  level_object_flags_write(self, flags);
  uint16_t self_x = level_object_x_read(self);
  uint16_t player_x = player_object_layout_x_read(player);
  uint16_t distance_x = (uint16_t)(self_x - player_x);
  m68k_flags_sub16(c, player_x, self_x, distance_x);
  CHARGE(70 + 140 + 56 + 84 + 84);
  if ((int16_t)self_x < (int16_t)player_x) {
    uint16_t mirrored = (uint16_t)-distance_x;
    m68k_flags_sub16(c, distance_x, 0, mirrored);
    distance_x = mirrored;
    uint8_t unmirrored = level_object_flags_read(self);
    c->z = (uint8_t)((unmirrored & MIRROR_BIT) == 0);
    level_object_flags_write(self, (uint8_t)(unmirrored | MIRROR_BIT));
    CHARGE(56 + 28 + 140);
  } else {
    CHARGE(70);
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance_x;
  SYNC(0x0288C4);

  self = c->a[0];
  player = c->a[1];
  distance_x = (uint16_t)c->d[0];
  m68k_flags_cmp16(c, REACH_X, distance_x, (uint16_t)(distance_x - REACH_X));
  if ((int16_t)distance_x > REACH_X) {
    CHARGE(56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t self_y = level_object_y_read(self);
  uint16_t player_y = player_object_layout_y_read(player);
  uint16_t height_above = (uint16_t)(self_y - player_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | height_above;
  m68k_flags_sub16(c, player_y, self_y, height_above);
  CHARGE(56 + 56 + 84 + 84);
  if ((int16_t)self_y < (int16_t)player_y) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  m68k_flags_cmp16(c, REACH_ABOVE, height_above, (uint16_t)(height_above - REACH_ABOVE));
  if ((int16_t)height_above > REACH_ABOVE) {
    CHARGE(56 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  object_slot_frame_write(self, 0);
  uint8_t state = level_object_state_read(self);
  uint8_t next_state = (uint8_t)(state + NEXT_STATE_STEP);
  level_object_state_write(self, next_state);
  m68k_flags_add8(c, NEXT_STATE_STEP, state, next_state);
  CHARGE(56 + 56 + 56 + 112 + 112 + 112);
  m68k_rts(c);
}
