#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TOP_MARGIN 0x20
#define SINK_VELOCITY 0x200
#define BRAKE_STEP 0xFF80

void hand_0291FE(struct cpu *c)
{
  SYNC(0x0291FE);

  uint32_t object = c->a[0];
  uint16_t y = rd16(object + object_slot_position_y);
  uint16_t top = (uint16_t)(y - TOP_MARGIN);
  uint16_t surface = rd16(gameplay_shared_value);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | top;
  CHARGE(84 + 56 + 84);

  if ((int16_t)top <= (int16_t)surface) {
    wr16(object + object_slot_velocity_y, SINK_VELOCITY);
    /* X comes from the subi; the cmp and the move leave it. */
    m68k_flags_sub16(c, TOP_MARGIN, y, top);
    m68k_flags_move16(c, SINK_VELOCITY);
    CHARGE(56 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  CHARGE(70 + 84);
  uint16_t top_y = rd16(object + patrol_object_y_min);
  if ((int16_t)top < (int16_t)top_y) {
    m68k_flags_sub16(c, TOP_MARGIN, y, top);
    m68k_flags_cmp16(c, top_y, top, (uint16_t)(top - top_y));
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t lower_top = (uint16_t)(top - TOP_MARGIN);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | lower_top;
  CHARGE(56 + 56 + 84);
  if ((int16_t)lower_top <= (int16_t)surface) {
    m68k_flags_sub16(c, TOP_MARGIN, top, lower_top);
    m68k_flags_cmp16(c, surface, lower_top, (uint16_t)(lower_top - surface));
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t velocity = rd16(object + object_slot_velocity_y);
  uint16_t braked = (uint16_t)(velocity + BRAKE_STEP);
  wr16(object + object_slot_velocity_y, braked);
  m68k_flags_add16(c, BRAKE_STEP, velocity, braked);
  CHARGE(56 + 140 + 112);
  m68k_rts(c);
}
