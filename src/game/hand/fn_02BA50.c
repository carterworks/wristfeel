#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RIGHT_MARGIN 0x190
#define LEFT_MARGIN 0x50

void hand_02BA50(struct cpu *c)
{
  SYNC(0x02BA50);

  uint16_t x = rd16(c->a[0] + object_slot_position_x);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;

  uint16_t camera = rd16(camera_x);
  uint16_t right_edge = (uint16_t)(camera + RIGHT_MARGIN);
  /* X survives from the addi that formed the edge: cmp and moveq leave X alone. */
  c->x = (uint8_t)(camera + RIGHT_MARGIN > 0xFFFF);
  uint32_t outside;
  CHARGE(84 + 84 + 56 + 28);
  if ((int16_t)x >= (int16_t)right_edge) {
    outside = 1;
    CHARGE(70);
  } else {
    camera = rd16(camera_x);
    uint16_t left_edge = (uint16_t)(camera - LEFT_MARGIN);
    c->x = (uint8_t)(camera >= LEFT_MARGIN);
    outside = (int16_t)x <= (int16_t)left_edge;
    CHARGE(56 + 84 + 56 + 28);
    if (outside)
      CHARGE(70);
    else
      CHARGE(56);
  }

  c->d[0] = outside;
  m68k_flags_move32(c, outside);
  CHARGE(28 + 112);
  m68k_rts(c);
}
