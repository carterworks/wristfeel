#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_SPEED_X 0xFD00
#define FAR_SPEED_X 0x0200
#define NEAR_SPEED_X_PAL 0xFC67
#define FAR_SPEED_X_PAL 0x0266
#define NEAR_DISTANCE 0x40

void hand_03A97C(struct cpu *c)
{
  SYNC(0x03A97C);
  uint32_t self = c->a[0];
  uint8_t level = rd8(difficulty_level);
  uint16_t level_offset = (uint16_t)(level + level);
  /* add.w d0,d0 on a zero-extended byte never carries, so it leaves X clear. */
  c->x = 0;
  uint8_t pal = rd8(is_pal);
  uint32_t jump_table = pal ? routine_590_jump_velocity_pal_table : routine_590_jump_velocity_table;
  c->a[3] = jump_table;
  uint16_t velocity_y = rd16(jump_table + level_offset);
  c->d[0] = velocity_y;
  object_slot_velocity_y_write(self, velocity_y);
  /* The velocity write can land on is_pal, so the original reads it again here. */
  uint8_t pal_speeds = rd8(is_pal);
  uint16_t near_speed = pal_speeds ? NEAR_SPEED_X_PAL : NEAR_SPEED_X;
  uint16_t far_speed = pal_speeds ? FAR_SPEED_X_PAL : FAR_SPEED_X;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | near_speed;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | far_speed;
  m68k_flags_move16(c, pal_speeds ? far_speed : 0);
  CHARGE(28 + 84 + 28 + 56 + 84 + 98 + 84 + 56 + 56 + 84);
  if (pal) {
    CHARGE(56 + 56);
  } else {
    CHARGE(70);
  }
  if (pal_speeds) {
    CHARGE(56 + 56 + 56);
  } else {
    CHARGE(70);
  }
  SYNC(0x03A9B0);

  self = c->a[0];
  uint16_t target_x = level_object_x_read(c->a[1]);
  uint16_t self_x = level_object_x_read(self);
  uint16_t distance = (uint16_t)(target_x - self_x);
  c->x = (uint8_t)(target_x < self_x);
  near_speed = (uint16_t)c->d[1];
  far_speed = (uint16_t)c->d[2];
  CHARGE(84 + 84);
  if ((int16_t)distance < 0) {
    uint16_t negated = (uint16_t)-distance;
    distance = negated;
    near_speed = (uint16_t)-near_speed;
    uint16_t negated_far = (uint16_t)-far_speed;
    c->x = (uint8_t)(far_speed != 0);
    far_speed = negated_far;
    CHARGE(56 + 28 + 28 + 28);
  } else {
    CHARGE(70);
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | distance;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | far_speed;
  uint16_t speed_x = near_speed;
  CHARGE(56);
  if ((int16_t)distance <= NEAR_DISTANCE) {
    CHARGE(70);
  } else {
    speed_x = far_speed;
    CHARGE(56 + 28);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | speed_x;
  object_slot_velocity_x_write(self, speed_x);
  m68k_flags_move16(c, speed_x);
  CHARGE(84 + 112);
  m68k_rts(c);
}
