#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PATROL_RIGHT 0x0080
#define PATROL_LEFT 0xFF80
#define BOB_DOWN 0x0100
#define BOB_UP 0xFF00
#define BOB_FRAME_BIT 0x10u

void hand_023862(struct cpu *c)
{
  SYNC(0x023862);

  uint32_t object = c->a[0];
  uint16_t x = level_object_x_read(object);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
  uint16_t velocity_x = object_slot_velocity_x_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | velocity_x;
  m68k_flags_move16(c, velocity_x);
  CHARGE(84 + 84);
  int turn_right;
  if ((int16_t)velocity_x < 0) {
    uint16_t left_x = rd16(object + state_timer_object_left_x);
    m68k_flags_cmp16(c, left_x, x, (uint16_t)(x - left_x));
    turn_right = (int16_t)x <= (int16_t)left_x;
    CHARGE(70 + 84);
    if (turn_right)
      CHARGE(70 + 112 + 70);
    else
      CHARGE(56 + 112);
  } else {
    uint16_t right_x = rd16(object + state_timer_object_right_x);
    m68k_flags_cmp16(c, right_x, x, (uint16_t)(x - right_x));
    turn_right = (int16_t)x < (int16_t)right_x;
    CHARGE(56 + 84);
    if (turn_right)
      CHARGE(56 + 112 + 70);
    else
      CHARGE(70 + 112);
  }
  object_slot_velocity_x_write(object, turn_right ? PATROL_RIGHT : PATROL_LEFT);

  uint8_t frames_low = rd8(object + state_timer_object_bytes_state_frames_low);
  int bob_down = (frames_low & BOB_FRAME_BIT) != 0;
  uint16_t velocity_y = bob_down ? BOB_DOWN : BOB_UP;
  object_slot_velocity_y_write(object, velocity_y);
  m68k_flags_move16(c, velocity_y);
  CHARGE(112);
  if (bob_down)
    CHARGE(56 + 112 + 70);
  else
    CHARGE(70 + 112);
  CHARGE(112);
  m68k_rts(c);
}
