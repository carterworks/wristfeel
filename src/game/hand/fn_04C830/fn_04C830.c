#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CAMERA_X_PARALLAX_MASK 0x0FFFu
#define CAMERA_X_PARALLAX_SHIFT 3
#define CAMERA_Y_PARALLAX_SHIFT_NTSC 5
#define CAMERA_Y_PARALLAX_SHIFT_PAL 6

void hand_04C830(struct cpu *c)
{
  SYNC(0x04C830);
  uint32_t object = c->a[0];
  wr16(object + object_slot_position_x, rd16(object + routine_210_object_base_x));
  wr16(object + object_slot_position_y, rd16(object + routine_210_object_base_y));

  uint16_t view_x = rd16(camera_x);
  uint16_t x_lag = (uint16_t)((view_x & CAMERA_X_PARALLAX_MASK) >> CAMERA_X_PARALLAX_SHIFT);
  uint16_t parallax_x = (uint16_t)(view_x - x_lag);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | parallax_x;
  uint16_t view_y = rd16(camera_y);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | view_y;
  CHARGE(140 + 140 + 70 + 84 + 28 + 56 + 84 + 28 + 84 + 28 + 84);
  int shift;
  if (is_pal_read() != 0) {
    shift = CAMERA_Y_PARALLAX_SHIFT_PAL;
    CHARGE(56 + 126 + 70);
  } else {
    shift = CAMERA_Y_PARALLAX_SHIFT_NTSC;
    CHARGE(70 + 112);
  }
  uint16_t y_lag = (uint16_t)(view_y >> shift);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y_lag;
  m68k_flags_logic16(c, y_lag);
  c->c = (uint8_t)((view_y >> (shift - 1)) & 1);
  /* lsr sets X with the last bit shifted out */
  c->x = c->c;
  SYNC(0x04C862);

  uint16_t lag = (uint16_t)(c->d[0] & 0xFFFFu);
  uint16_t parallax_y = (uint16_t)((c->d[2] & 0xFFFFu) - lag);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | parallax_y;
  uint16_t base_x = rd16(c->a[0] + object_slot_position_x);
  wr16(c->a[0] + object_slot_position_x, (uint16_t)(base_x + (c->d[1] & 0xFFFFu)));
  uint16_t base_y = rd16(c->a[0] + object_slot_position_y);
  uint16_t y = (uint16_t)(base_y + parallax_y);
  wr16(c->a[0] + object_slot_position_y, y);
  m68k_flags_add16(c, parallax_y, base_y, y);
  /* add sets X like C */
  c->x = c->c;
  CHARGE(28 + 112 + 112 + 112);
  m68k_rts(c);
}
