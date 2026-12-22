#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define OFFSET_X 0xA0
#define OFFSET_Y 0x100
#define LAUNCH_VELOCITY_Y_NTSC 0xF400u
#define LAUNCH_VELOCITY_Y_PAL 0xF19Au

void hand_02FF86(struct cpu *c)
{
  SYNC(0x02FF86);

  uint16_t x = (uint16_t)(saved_camera_x_read() + OFFSET_X);
  level_object_x_write(c->a[0], x);

  uint16_t saved_y = saved_camera_y_read();
  uint16_t y = (uint16_t)(saved_y + OFFSET_Y);
  c->x = y < saved_y;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  level_object_y_write(c->a[0], y);

  uint32_t velocity_y = LAUNCH_VELOCITY_Y_NTSC;
  int clocks = 0;
  clocks += 84 + 56 + 84 + 84 + 56 + 84 + 84 + 84;
  if (is_pal_read() != 0) {
    velocity_y = LAUNCH_VELOCITY_Y_PAL;
    clocks += 56 + 84;
  } else {
    clocks += 70;
  }
  c->d[7] = velocity_y;
  object_slot_velocity_x_write(c->a[0], 0);
  object_slot_velocity_y_write(c->a[0], (uint16_t)velocity_y);
  m68k_flags_move32(c, velocity_y);

  clocks += 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
