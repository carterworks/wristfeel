#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SWAY_SPEED 0x100
#define SWAY_LEFT_FRAME_BIT 0x08
#define BOB_LOWEST_ABOVE_ZONE_BOTTOM 0x30
#define BOB_HIGHEST_ABOVE_ZONE_BOTTOM 0x70

static void reverse_velocity_y(struct cpu *c, uint32_t object)
{
  uint16_t velocity_y = object_slot_velocity_y_read(object);
  uint16_t reversed = (uint16_t)-velocity_y;
  object_slot_velocity_y_write(object, reversed);
  m68k_flags_sub16(c, velocity_y, 0, reversed);
}

void hand_04AB36(struct cpu *c)
{
  SYNC(0x04AB36);

  uint32_t object = c->a[0];
  uint16_t sway = SWAY_SPEED;
  m68k_flags_move16(c, sway);
  uint8_t frame_low = frame_counter_layout_low_byte_read(frame_counter);
  if (frame_low & SWAY_LEFT_FRAME_BIT) {
    sway = (uint16_t)-SWAY_SPEED;
    m68k_flags_sub16(c, SWAY_SPEED, 0, sway);
    CHARGE(56 + 112 + 56 + 28);
  } else {
    c->z = 1;
    CHARGE(56 + 112 + 70);
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | sway;

  SYNC(0x04AB44);

  object_slot_velocity_x_write(object, sway);
  uint32_t zone = routine_11c_object_zone_read(object);
  c->a[1] = zone;
  uint16_t y = level_object_y_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  uint16_t zone_bottom = rd16(zone + routine_11c_zone_y_max);
  CHARGE(84 + 112 + 84 + 84 + 84);

  uint16_t turn_y;
  int reached;
  if ((int16_t)object_slot_velocity_y_read(object) >= 0) {
    turn_y = (uint16_t)(zone_bottom - BOB_LOWEST_ABOVE_ZONE_BOTTOM);
    m68k_flags_sub16(c, BOB_LOWEST_ABOVE_ZONE_BOTTOM, zone_bottom, turn_y);
    reached = (int16_t)y >= (int16_t)turn_y;
    CHARGE(56 + 56 + 28);
  } else {
    turn_y = (uint16_t)(zone_bottom - BOB_HIGHEST_ABOVE_ZONE_BOTTOM);
    m68k_flags_sub16(c, BOB_HIGHEST_ABOVE_ZONE_BOTTOM, zone_bottom, turn_y);
    reached = (int16_t)y <= (int16_t)turn_y;
    CHARGE(70 + 56 + 28);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | turn_y;
  m68k_flags_cmp16(c, turn_y, y, (uint16_t)(y - turn_y));

  if (!reached) {
    CHARGE(56 + 112);
    m68k_rts(c);
    return;
  }
  reverse_velocity_y(c, object);
  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
