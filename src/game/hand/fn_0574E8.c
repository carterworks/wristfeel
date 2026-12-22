#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FLOOR_Y 0xF0
#define REST_FRAMES 0x0A

void hand_0574E8(struct cpu *c)
{
  SYNC(0x0574E8);

  uint32_t object = c->a[0];
  uint16_t y = rd16(object + object_slot_position_y);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | y;
  if ((int16_t)y < FLOOR_Y) {
    m68k_flags_cmp16(c, FLOOR_Y, y, (uint16_t)(y - FLOOR_Y));
    CHARGE(84 + 56 + 56 + 70);
    m68k_jump_to(c, 0x055D36, 0x0574F2);
  }
  if (y != FLOOR_Y) {
    floor_rebound_object_rest_frames_write(object, REST_FRAMES);
    wr16(object + object_slot_position_y, FLOOR_Y);
    m68k_flags_move16(c, FLOOR_Y);
    CHARGE(84 + 56 + 70 + 56 + 112 + 112 + 112);
    m68k_rts(c);
    return;
  }

  c->d[1] = 1;
  uint16_t rest = floor_rebound_object_rest_frames_read(object);
  uint16_t rest_left = (uint16_t)(rest - 1);
  floor_rebound_object_rest_frames_write(object, rest_left);
  if (!(rest_left & 0x8000u)) {
    m68k_flags_sub16(c, 1, rest, rest_left);
    CHARGE(84 + 56 + 70 + 70 + 28 + 112 + 56 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t velocity = object_slot_velocity_y_read(object);
  uint16_t rebound = (uint16_t)(0 - velocity);
  c->d[1] = rebound;
  object_slot_velocity_y_write(object, rebound);
  /* X stays from the neg.w; the move.w sets the rest. */
  m68k_flags_sub16(c, velocity, 0, rebound);
  m68k_flags_move16(c, rebound);
  CHARGE(84 + 56 + 70 + 70 + 28 + 112 + 70 + 84 + 28 + 84 + 70);
  m68k_jump_to(c, 0x055D36, 0x05751A);
}
