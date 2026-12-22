#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RIGHT_MARGIN 0x140
#define BOTTOM_MARGIN 0xE0

void hand_053A84(struct cpu *c)
{
  SYNC(0x053A84);

  uint32_t object = c->a[0];
  uint32_t clocks = 84;
  int outside = 1;
  uint16_t x = level_object_x_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | x;
  if ((int16_t)x < 0) {
    clocks += 70;
  } else {
    uint16_t camera_right = rd16(camera_max_x);
    uint16_t right_limit = (uint16_t)(camera_right + RIGHT_MARGIN);
    /* X is the carry out of addi.w; the cmp.w that follows leaves it. */
    c->x = ((uint32_t)camera_right + RIGHT_MARGIN) >> 16;
    c->d[1] = (c->d[1] & 0xFFFF0000u) | right_limit;
    clocks += 56 + 84 + 56 + 28;
    if ((int16_t)x > (int16_t)right_limit) {
      clocks += 70;
    } else {
      uint16_t y = level_object_y_read(object);
      c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
      clocks += 56 + 84;
      if ((int16_t)y < 0) {
        clocks += 70;
      } else {
        uint16_t camera_bottom = rd16(camera_max_y);
        uint16_t bottom_limit = (uint16_t)(camera_bottom + BOTTOM_MARGIN);
        c->x = ((uint32_t)camera_bottom + BOTTOM_MARGIN) >> 16;
        c->d[1] = (c->d[1] & 0xFFFF0000u) | bottom_limit;
        clocks += 56 + 84 + 56 + 28;
        if ((int16_t)y < (int16_t)bottom_limit) {
          outside = 0;
          m68k_flags_cmp16(c, bottom_limit, y, (uint16_t)(y - bottom_limit));
          clocks += 70;
        } else {
          clocks += 56;
        }
      }
    }
  }

  if (outside) {
    /* Replacing the return address makes the rts below free the object. */
    wr32(c->a[7], object_free_jump_b_addr);
    m68k_flags_move32(c, object_free_jump_b_addr);
    clocks += 140;
  }
  CHARGE(clocks + 112);
  m68k_rts(c);
}
