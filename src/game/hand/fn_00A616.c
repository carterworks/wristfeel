#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t clamp_moved(struct cpu *c, uint32_t moved, uint32_t delta, uint32_t lower,
                            uint32_t upper)
{
  uint32_t min = rd32(lower);
  m68k_flags_cmp32(c, min, moved, moved - min);
  if ((int32_t)moved < (int32_t)min) {
    wr32(delta, 0);
    uint32_t bound = rd32(lower);
    m68k_flags_move32(c, bound);
    CHARGE(70 + 168 + 112 + 70);
    return bound;
  }
  uint32_t max = rd32(upper);
  m68k_flags_cmp32(c, max, moved, moved - max);
  if ((int32_t)moved > (int32_t)max) {
    wr32(delta, 0);
    uint32_t bound = rd32(upper);
    m68k_flags_move32(c, bound);
    CHARGE(56 + 126 + 70 + 168 + 112);
    return bound;
  }
  CHARGE(56 + 126 + 56 + 70);
  return moved;
}

void hand_00A616(struct cpu *c)
{
  SYNC(0x00A616);

  uint32_t camera = c->a[1];
  wr32(camera + camera_block_previous_x, rd32(camera + camera_block_x));
  uint32_t x = rd32(camera + camera_block_x);
  uint32_t dx = rd32(camera + camera_block_dx);
  uint32_t moved_x = x + dx;
  m68k_flags_add32(c, dx, x, moved_x);
  CHARGE(196 + 112 + 126 + 126);
  c->d[0] = clamp_moved(c, moved_x, camera + camera_block_dx, camera + camera_block_min_x,
                        camera + camera_block_max_x);

  SYNC(0x00A64C);
  wr32(camera + camera_block_x, c->d[0]);
  uint32_t y = rd32(camera + camera_block_y);
  wr32(camera + camera_block_previous_y, y);
  c->d[0] = rd32(camera + camera_block_y);
  m68k_flags_move32(c, c->d[0]);
  CHARGE(112 + 196 + 112);

  SYNC(0x00A65A);
  uint32_t dy = rd32(camera + camera_block_dy);
  uint32_t moved_y = c->d[0] + dy;
  m68k_flags_add32(c, dy, c->d[0], moved_y);
  CHARGE(126 + 126);
  c->d[0] = clamp_moved(c, moved_y, camera + camera_block_dy, camera + camera_block_min_y,
                        camera + camera_block_max_y);
  wr32(camera + camera_block_y, c->d[0]);
  m68k_flags_move32(c, c->d[0]);
  CHARGE(112 + 112);
  m68k_rts(c);
}
