#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MATCH_DISTANCE 0x20

static int axis_within(struct cpu *c, uint32_t object, uint32_t target, uint32_t field, int *clocks)
{
  int16_t own = (int16_t)rd16(object + field);
  int16_t other = (int16_t)rd16(target + field);
  int16_t gap = (int16_t)(own - other);
  *clocks += 84 + 84 + 70 + 56;
  /* X survives to the caller: the original's sub.w and neg.w both set it. */
  c->x = (uint8_t)(own < other || (uint16_t)own < (uint16_t)other);
  if (own < other) {
    gap = (int16_t)-gap;
    *clocks += 14;
  }
  return gap <= MATCH_DISTANCE;
}

void hand_031640(struct cpu *c)
{
  SYNC(0x031640);

  uint32_t object = c->a[0];
  uint32_t target = (uint32_t)(int32_t)(int16_t)rd16(object + object_slot_sprite_record);
  c->a[1] = target;

  int clocks = 84;
  int inside = axis_within(c, object, target, object_slot_position_x, &clocks);
  if (inside) {
    clocks += 56;
    inside = axis_within(c, object, target, object_slot_position_y, &clocks);
  }
  clocks += inside ? 56 + 56 + 112 : 70 + 56 + 112;

  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint32_t)inside;
  m68k_flags_move16(c, (uint32_t)inside);
  CHARGE(clocks);
  c->n ^= 1;
  m68k_rts(c);
}
