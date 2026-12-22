#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VIEW_MARGIN_LEFT 0x40
#define VIEW_SPAN 0x140

static void return_outside(struct cpu *c, uint32_t outside)
{
  c->d[0] = outside;
  m68k_flags_move32(c, outside);
}

void hand_0423D0(struct cpu *c)
{
  SYNC(0x0423D0);

  uint32_t object = c->a[0];
  uint16_t camera = (uint16_t)rd16(camera_x);
  uint16_t view_left = (uint16_t)(camera - VIEW_MARGIN_LEFT);
  m68k_flags_sub16(c, VIEW_MARGIN_LEFT, camera, view_left);
  if ((int16_t)view_left > (int16_t)span_object_left_x_read(object)) {
    return_outside(c, 1);
    CHARGE(84 + 56 + 84 + 70 + 28 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t view_right = (uint16_t)(view_left + VIEW_SPAN);
  m68k_flags_add16(c, VIEW_SPAN, view_left, view_right);
  if ((int16_t)view_right < (int16_t)span_object_right_x_read(object)) {
    return_outside(c, 1);
    CHARGE(84 + 56 + 84 + 56 + 56 + 84 + 70 + 28 + 112);
    m68k_rts(c);
    return;
  }
  return_outside(c, 0);
  CHARGE(84 + 56 + 84 + 56 + 56 + 84 + 56 + 28 + 112);
  m68k_rts(c);
}
