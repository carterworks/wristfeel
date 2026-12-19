#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0423F0(struct cpu *c)
{
  SYNC(0x0423F0);

  uint32_t object = c->a[0];
  uint32_t outside = 1;
  int16_t view_x = (int16_t)rd16(camera_x);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)view_x;
  if (view_x > (int16_t)camera_window_object_camera_x_max_read(object)) {
    CHARGE(84 + 84 + 70 + 28 + 112);
  } else if (view_x < (int16_t)camera_window_object_camera_x_min_read(object)) {
    CHARGE(84 + 84 + 56 + 84 + 70 + 28 + 112);
  } else {
    int16_t view_y = (int16_t)rd16(camera_y);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)view_y;
    if (view_y > (int16_t)camera_window_object_camera_y_max_read(object)) {
      CHARGE(84 + 84 + 56 + 84 + 56 + 84 + 84 + 70 + 28 + 112);
    } else if (view_y < (int16_t)camera_window_object_camera_y_min_read(object)) {
      CHARGE(84 + 84 + 56 + 84 + 56 + 84 + 84 + 56 + 84 + 70 + 28 + 112);
    } else {
      outside = 0;
      CHARGE(84 + 84 + 56 + 84 + 56 + 84 + 84 + 56 + 84 + 56 + 28 + 112);
    }
  }

  c->d[0] = outside;
  m68k_flags_move32(c, outside);
  m68k_rts(c);
}
