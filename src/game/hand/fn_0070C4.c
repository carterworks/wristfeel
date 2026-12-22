#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0070C4(struct cpu *c)
{
  SYNC(0x0070C4);

  uint32_t camera = c->a[1];
  uint32_t x = rd32(camera + camera_block_x);
  c->d[0] = x;
  if ((int32_t)x < 0) {
    c->d[0] = 0;
    CHARGE(112 + 56 + 28);
  } else {
    CHARGE(112 + 70);
  }
  m68k_flags_move32(c, c->d[0]);

  SYNC(0x0070CC);
  wr32(camera + camera_block_previous_x, c->d[0]);
  x = rd32(camera + camera_block_x);
  uint32_t dx = rd32(camera + camera_block_dx);
  uint32_t moved_x = x + dx;
  m68k_flags_add32(c, dx, x, moved_x);
  c->d[0] = moved_x;
  uint32_t min_x = rd32(camera + camera_block_min_x);
  m68k_flags_cmp32(c, min_x, moved_x, moved_x - min_x);
  if ((int32_t)moved_x < (int32_t)min_x) {
    c->d[0] = rd32(camera + camera_block_min_x);
    wr32(camera + camera_block_dx, 0);
    m68k_flags_move32(c, 0);
    CHARGE(112 + 112 + 126 + 126 + 70 + 112 + 168 + 70);
  } else {
    uint32_t max_x = rd32(camera + camera_block_max_x);
    m68k_flags_cmp32(c, max_x, moved_x, moved_x - max_x);
    if ((int32_t)moved_x > (int32_t)max_x) {
      c->d[0] = rd32(camera + camera_block_max_x);
      wr32(camera + camera_block_dx, 0);
      m68k_flags_move32(c, 0);
      CHARGE(112 + 112 + 126 + 126 + 56 + 126 + 70 + 112 + 168);
    } else {
      CHARGE(112 + 112 + 126 + 126 + 56 + 126 + 56 + 70);
    }
  }

  SYNC(0x007100);
  wr32(camera + camera_block_x, c->d[0]);
  wr32(camera + camera_block_previous_y, rd32(camera + camera_block_y));
  uint32_t y = rd32(camera + camera_block_y);
  uint32_t dy = rd32(camera + camera_block_dy);
  uint32_t moved_y = y + dy;
  m68k_flags_add32(c, dy, y, moved_y);
  c->d[0] = moved_y;
  uint32_t min_y = rd32(camera + camera_block_min_y);
  m68k_flags_cmp32(c, min_y, moved_y, moved_y - min_y);
  if ((int32_t)moved_y < (int32_t)min_y) {
    c->d[0] = rd32(camera + camera_block_min_y);
    wr32(camera + camera_block_dy, 0);
    m68k_flags_move32(c, 0);
    CHARGE(112 + 196 + 112 + 126 + 126 + 70 + 112 + 168 + 70);
  } else {
    CHARGE(112 + 196 + 112 + 126 + 126 + 56);

    SYNC(0x007118);
    uint32_t max_y = rd32(camera + camera_block_max_y);
    m68k_flags_cmp32(c, max_y, moved_y, moved_y - max_y);
    if ((int32_t)moved_y > (int32_t)max_y) {
      c->d[0] = rd32(camera + camera_block_max_y);
      wr32(camera + camera_block_dy, 0);
      m68k_flags_move32(c, 0);
      CHARGE(126 + 70 + 112 + 168);
    } else {
      CHARGE(126 + 56 + 70);
    }
  }

  SYNC(0x00713A);
  wr32(camera + camera_block_y, c->d[0]);
  m68k_flags_move32(c, c->d[0]);
  CHARGE(112 + 112);
  m68k_rts(c);
}
