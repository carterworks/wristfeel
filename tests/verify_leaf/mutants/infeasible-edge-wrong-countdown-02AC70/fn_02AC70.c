#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02AC70(struct cpu *c)
{
  SYNC(0x02AC70);

  uint16_t long_countdown = 0xAA;
  uint16_t short_countdown = 0x55;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | short_countdown;

  uint8_t side = frame_counter_layout_low_byte_read(frame_counter) & 1;
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | side;
  routine_5b8_side_choice_write(side);

  uint16_t countdown = long_countdown;
  int clocks;
  clocks = 56 + 56 + 84 + 56 + 84;
  if (side) {
    countdown = short_countdown;
    clocks += 56 + 28;
  } else {
    clocks += 70;
  }

  int8_t angle_high = (int8_t)rd8(c->a[0] + object_slot_state_scratch_b);
  clocks += 112;
  if (angle_high >= (int8_t)0x80) {
    clocks += 70;
  } else {
    countdown = short_countdown;
    clocks += 56 + 28;
  }

  c->d[1] = (c->d[1] & 0xFFFF0000u) | countdown;
  routine_5b8_countdown_write(countdown);
  m68k_flags_move16(c, countdown);
  clocks += 84 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
