#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FALL_FRAMES_LIMIT 0x7F

void hand_017472(struct cpu *c)
{
  SYNC(0x017472);

  uint16_t max_speed = (uint16_t)rd16(level_bound_y_max);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | max_speed;
  uint16_t speed = (uint16_t)object_slot_velocity_y_read(c->a[0]);

  CHARGE(84 + 84);
  if ((int16_t)speed < 0) {
    CHARGE(70);
  } else {
    CHARGE(56 + 112);
    int8_t fall_frames = (int8_t)rd8(c->a[0] + falling_object_layout_fall_frames);
    if (fall_frames >= FALL_FRAMES_LIMIT) {
      CHARGE(70);
    } else {
      wr8(c->a[0] + falling_object_layout_fall_frames, (uint8_t)(fall_frames + 1));
      CHARGE(56 + 112);
    }
  }

  uint16_t gravity = (uint16_t)rd16(level_bound_y_span);
  uint16_t new_speed = (uint16_t)(speed + gravity);
  m68k_flags_add16(c, gravity, speed, new_speed);
  CHARGE(84 + 28);
  if ((int16_t)new_speed <= (int16_t)max_speed) {
    CHARGE(70);
  } else {
    new_speed = max_speed;
    CHARGE(56 + 28);
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | new_speed;
  object_slot_velocity_y_write(c->a[0], new_speed);
  m68k_flags_move16(c, new_speed);
  CHARGE(84 + 112);
  m68k_rts(c);
}
