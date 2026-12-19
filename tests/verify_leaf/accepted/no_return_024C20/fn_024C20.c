#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FAST_PHASE_BIT 0x80u
#define FAST_SPEED 0x280u
#define SLOW_SPEED 0x200u
#define MOVING_RIGHT 0x80u
#define NOT_MOVING_RIGHT 0x7Fu

void hand_024C20(struct cpu *c)
{
  SYNC(0x024C20);
  uint32_t object = c->a[0];
  uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
  int clocks = 112;
  uint16_t speed;
  if (frame_low & FAST_PHASE_BIT) {
    speed = FAST_SPEED;
    clocks += 56 + 56 + 70;
  } else {
    speed = SLOW_SPEED;
    clocks += 70 + 56;
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | speed;

  uint16_t x = rd16(object + object_slot_position_x);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
  int check_right = (object_slot_flags_read(object) & MOVING_RIGHT) != 0;
  clocks += 84 + 112;
  if (check_right) {
    m68k_flags_move16(c, x);
    c->z = 0;
    clocks += 56;
  } else {
    clocks += 70;
  }

  for (;;) {
    if (check_right) {
      CHARGE(clocks);
      SYNC(0x024C40);
      clocks = 84;
      uint16_t x_max = rd16(object + patrol_object_x_max);
      if ((int16_t)x <= (int16_t)x_max) {
        object_slot_velocity_x_write(object, speed);
        uint8_t old_flags = object_slot_flags_read(object);
        object_slot_flags_write(object, (uint8_t)(old_flags | MOVING_RIGHT));
        m68k_flags_move16(c, speed);
        c->z = (uint8_t)((old_flags & MOVING_RIGHT) == 0);
        clocks += 56 + 84 + 140 + 112;
        CHARGE(clocks);
        m68k_rts(c);
        return;
      }
      clocks += 70;
    }
    uint16_t x_min = rd16(object + patrol_object_x_min);
    clocks += 84;
    if ((int16_t)x < (int16_t)x_min) {
      m68k_flags_cmp16(c, x_min, x, (uint16_t)(x - x_min));
      clocks += 70;
      check_right = 1;
      continue;
    }
    uint16_t leftward = (uint16_t)(0 - speed);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | leftward;
    object_slot_velocity_x_write(object, leftward);
    uint8_t old_flags = object_slot_flags_read(object);
    object_slot_flags_write(object, (uint8_t)(old_flags & NOT_MOVING_RIGHT));
    m68k_flags_move16(c, leftward);
    c->z = (uint8_t)((old_flags & MOVING_RIGHT) == 0);
    /* neg.w d0 is the last instruction that sets X: the speed is never zero, so X is 1 */
    c->x = 1;
    clocks += 56 + 28 + 84 + 140 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
}
