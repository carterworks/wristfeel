#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SWAY_SPEED 0x100u
#define SWAY_LEFT_FRAME_BIT 0x04u
#define BOB_LOWEST_BELOW_ZONE_TOP 0x40u

void hand_04AAFC(struct cpu *c)
{
  SYNC(0x04AAFC);
  uint16_t sway = SWAY_SPEED;
  uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
  if (frame_low & SWAY_LEFT_FRAME_BIT) {
    sway = (uint16_t)(0 - SWAY_SPEED);
    m68k_flags_sub16(c, SWAY_SPEED, 0, sway);
    /* neg sets X like C */
    c->x = c->c;
    CHARGE(56 + 112 + 56 + 28);
  } else {
    m68k_flags_move16(c, sway);
    c->z = 1;
    CHARGE(56 + 112 + 70);
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | sway;
  SYNC(0x04AB0A);

  uint32_t object = c->a[0];
  object_slot_velocity_x_write(object, (uint16_t)(c->d[0] & 0xFFFFu));
  uint32_t zone = routine_11c_object_zone_read(object);
  c->a[1] = zone;
  uint16_t y = rd16(object + object_slot_position_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  uint16_t zone_top = rd16(zone + routine_11c_zone_y_min);
  uint16_t velocity_y = object_slot_velocity_y_read(object);
  int clocks = 0;
  clocks += 84 + 112 + 84 + 84 + 84;

  uint16_t turn_y;
  int reached;
  if ((int16_t)velocity_y > 0) {
    turn_y = (uint16_t)(zone_top + BOB_LOWEST_BELOW_ZONE_TOP);
    /* addi sets X like C */
    c->x = (uint8_t)(((uint32_t)zone_top + BOB_LOWEST_BELOW_ZONE_TOP) >> 16);
    reached = (int16_t)y >= (int16_t)turn_y;
    clocks += 70 + 56 + 28;
  } else {
    turn_y = zone_top;
    reached = (int16_t)y <= (int16_t)turn_y;
    clocks += 56 + 28;
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | turn_y;

  if (!reached) {
    m68k_flags_cmp16(c, turn_y, y, (uint16_t)(y - turn_y));
    clocks += 56 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
  uint16_t reversed = (uint16_t)(0 - velocity_y);
  object_slot_velocity_y_write(object, reversed);
  m68k_flags_sub16(c, velocity_y, 0, reversed);
  /* neg sets X like C */
  c->x = c->c;
  clocks += 70 + 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
