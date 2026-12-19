#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02118C(struct cpu *c)
{
  SYNC(0x02118C);

  uint16_t row_offset = (uint16_t)(level_object_substate_read(c->a[0]) * x_window_layout_size);
  uint32_t row = camera_x_window_table + (uint32_t)(int32_t)(int16_t)row_offset;
  uint16_t camera = (uint16_t)rd16(camera_x);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | camera;

  int clocks = 0;
  clocks += 28 + 84 + 42 + 28 + 84 + 98;
  int outside;
  if ((int16_t)camera < (int16_t)x_window_layout_min_read(row)) {
    outside = 1;
    clocks += 70;
  } else {
    outside = (int16_t)camera > (int16_t)x_window_layout_max_read(row);
    clocks += 56 + 98;
    clocks += outside ? 70 : 56;
  }

  c->x = 0;
  c->d[0] = (uint32_t)outside;
  m68k_flags_move16(c, (uint32_t)outside);

  clocks += 56 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
