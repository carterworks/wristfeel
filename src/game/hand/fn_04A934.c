#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_SPAWN_INDEX_LIMIT 1
#define PARALLAX_MASK 0x1FFFu
#define NEAR_DIVISOR 5u
#define FAR_SHIFT 2
#define FAR_CAMERA_MARGIN 0x40u
#define WRAP_STEP 0x200u
#define CAMERA_Y_SHIFT_NTSC 5
#define CAMERA_Y_SHIFT_PAL 6

static int add_wrap_unless_camera_left(struct cpu *c, uint16_t *x, uint16_t camera_edge)
{
  if ((int16_t)camera_edge < (int16_t)*x) {
    m68k_flags_cmp16(c, *x, camera_edge, (uint16_t)(camera_edge - *x));
    return 0;
  }
  uint16_t wrapped = (uint16_t)(*x + WRAP_STEP);
  m68k_flags_add16(c, WRAP_STEP, *x, wrapped);
  /* addi sets X like C */
  c->x = c->c;
  *x = wrapped;
  return 1;
}

void hand_04A934(struct cpu *c)
{
  SYNC(0x04A934);
  uint32_t object = c->a[0];
  uint16_t view_x = rd16(camera_x);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | view_x;
  uint8_t spawn_index = rd8(object + routine_22c_object_spawn_index);
  CHARGE(84 + 112);

  if ((int8_t)spawn_index <= NEAR_SPAWN_INDEX_LIMIT) {
    m68k_flags_cmp8(c, NEAR_SPAWN_INDEX_LIMIT, spawn_index,
                    (uint8_t)(spawn_index - NEAR_SPAWN_INDEX_LIMIT));
    CHARGE(56);
    SYNC(0x04A940);

    uint16_t masked = (uint16_t)(c->d[1] & PARALLAX_MASK);
    uint32_t dividend = (c->d[0] & 0xFFFF0000u) | masked;
    c->d[0] = dividend;
    m68k_flags_logic16(c, masked);
    int divide = m68k_divu_cycles(dividend, NEAR_DIVISOR);
    uint32_t quotient = dividend / NEAR_DIVISOR;
    if (quotient <= 0xFFFFu) {
      c->d[0] = quotient | ((dividend % NEAR_DIVISOR) << 16);
      m68k_flags_move16(c, quotient);
      m68k_refresh_skip(c, 28 + 56 + 7 * (int64_t)divide);
    } else {
      c->v = 1;
    }
    CHARGE(28 + 56 + 28 + 7 * divide);
    SYNC(0x04A94A);

    object = c->a[0];
    uint16_t lag = (uint16_t)(c->d[0] & 0xFFFFu);
    uint16_t start = (uint16_t)(c->d[1] & 0xFFFFu);
    uint16_t lagged = (uint16_t)(start - lag);
    uint16_t object_x = rd16(object + object_slot_position_x);
    uint16_t x = (uint16_t)(lagged + object_x);
    /* add.w is the last instruction that sets X unless the wrap step follows */
    c->x = (uint8_t)(((uint32_t)lagged + object_x) >> 16);
    uint16_t edge = rd16(camera_x);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | edge;
    int wrapped = add_wrap_unless_camera_left(c, &x, edge);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
    CHARGE(28 + 84 + 84 + 28);
    if (wrapped) {
      CHARGE(56 + 56 + 70);
    } else {
      CHARGE(70);
    }
  } else {
    uint16_t lag = (uint16_t)((view_x & PARALLAX_MASK) >> FAR_SHIFT);
    uint16_t lagged = (uint16_t)(view_x - lag);
    uint16_t x = (uint16_t)(lagged + rd16(object + object_slot_position_x));
    uint16_t view_edge = rd16(camera_x);
    uint16_t edge = (uint16_t)(view_edge - FAR_CAMERA_MARGIN);
    /* subi is the last instruction that sets X unless the wrap step follows */
    c->x = (uint8_t)(view_edge < FAR_CAMERA_MARGIN);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | edge;
    int wrapped = add_wrap_unless_camera_left(c, &x, edge);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
    CHARGE(70 + 28 + 56 + 70 + 28 + 84 + 84 + 56 + 28);
    if (wrapped) {
      CHARGE(56 + 56);
    } else {
      CHARGE(70);
    }
  }
  SYNC(0x04A97E);

  uint16_t view_y = rd16(camera_y);
  int shift;
  CHARGE(84 + 28 + 84);
  if (is_pal_read() != 0) {
    shift = CAMERA_Y_SHIFT_PAL;
    CHARGE(56 + 126 + 70);
  } else {
    shift = CAMERA_Y_SHIFT_NTSC;
    CHARGE(70 + 112);
  }
  uint16_t lag_y = (uint16_t)(view_y >> shift);
  uint16_t offset_y = (uint16_t)(view_y - lag_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | lag_y;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | offset_y;
  wr16(c->a[0] + object_slot_position_x, (uint16_t)(c->d[1] & 0xFFFFu));
  uint16_t y = rd16(c->a[0] + object_slot_position_y);
  uint16_t moved_y = (uint16_t)(y + offset_y);
  wr16(c->a[0] + object_slot_position_y, moved_y);
  m68k_flags_add16(c, offset_y, y, moved_y);
  /* add sets X like C */
  c->x = c->c;
  CHARGE(28 + 84 + 112 + 112);
  m68k_rts(c);
}
