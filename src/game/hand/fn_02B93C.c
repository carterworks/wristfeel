#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MOVING_ANIMATION 2
#define MIRRORED 0x80
#define VELOCITY_RIGHT_NO_Y 0x03000000
#define VELOCITY_LEFT_NO_Y 0xFD000000

void hand_02B93C(struct cpu *c)
{
  SYNC(0x02B93C);

  uint32_t object = c->a[0];
  object_slot_animation_write(object, MOVING_ANIMATION);
  wr8(object + object_slot_frame_index, 0);

  if (routine_5b8_side_choice_read() == 0) {
    wr8(object + routine_5b8_object_mirror_bit, MIRRORED);
    wr32(object + object_slot_velocity_x, VELOCITY_RIGHT_NO_Y);
    m68k_flags_move32(c, VELOCITY_RIGHT_NO_Y);
    CHARGE(112 + 112 + 84 + 56 + 112 + 168 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + routine_5b8_object_mirror_bit, 0);
  wr32(object + object_slot_velocity_x, VELOCITY_LEFT_NO_Y);
  m68k_flags_move32(c, VELOCITY_LEFT_NO_Y);
  CHARGE(112 + 112 + 84 + 70 + 112 + 168 + 112);
  m68k_rts(c);
}
