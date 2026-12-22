#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SMALLEST_RADIUS 0x10
#define RADIUS_PER_ENTRY_SHIFT 2
#define PAN_TARGET_MIDDLE_X 0x100

void hand_04140A(struct cpu *c)
{
  SYNC(0x04140A);

  uint16_t entry =
      (uint16_t)((uint16_t)(orbit_radius_read() - SMALLEST_RADIUS) >> RADIUS_PER_ENTRY_SHIFT);
  uint16_t entry_offset = (uint16_t)(entry * 2);
  uint16_t speed = rd16(orbit_pan_speed_table + (uint32_t)(int16_t)entry_offset);
  /* X comes from add.w d0,d0 on a value lsr.w has already halved, so it never carries. */
  c->x = 0;
  CHARGE(84 + 56 + 70 + 28 + 98 + 140 + 112 + 112);

  if ((int16_t)level_pan_target_x_read() < PAN_TARGET_MIDDLE_X) {
    speed = (uint16_t)-speed;
    c->x = speed != 0;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }

  c->d[0] = (c->d[0] & 0xFFFF0000u) | speed;
  level_pan_speed_write(speed);
  m68k_flags_move16(c, speed);
  m68k_rts(c);
}
