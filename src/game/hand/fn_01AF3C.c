#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BELOW_MARGIN 0x10

void hand_01AF3C(struct cpu *c)
{
  SYNC(0x01AF3C);

  uint32_t object = c->a[0];
  uint8_t frame_timer = object_slot_frame_timer_read(object);
  m68k_flags_move8(c, frame_timer);
  if (frame_timer != 0) {
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  c->a[1] = (uint32_t)(int32_t)(int16_t)object_slot_previous_read(object);
  uint8_t height = object_size_bytes_size_b_low_read(c->a[1]);
  uint8_t margin = (uint8_t)(height + BELOW_MARGIN);
  m68k_flags_add8(c, BELOW_MARGIN, height, margin);
  uint16_t own_y = level_object_y_read(object);
  uint16_t y = (uint16_t)(margin + own_y);
  m68k_flags_add16(c, own_y, margin, y);
  c->d[0] = y;
  level_object_y_write(c->a[1], y);
  c->a[2] = (uint32_t)(int32_t)(int16_t)carrier_object_carried_object_read(c->a[1]);
  level_object_y_write(c->a[2], y);
  m68k_flags_move16(c, y);

  CHARGE(84 + 84 + 84 + 28 + 84 + 56 + 84 + 84 + 84 + 84 + 112);
  m68k_rts(c);
}
