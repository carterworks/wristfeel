#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VELOCITY_TO_FIXED_SHIFT 8

static uint32_t velocity_to_fixed(struct cpu *c, uint16_t velocity)
{
  uint32_t step = (uint32_t)((int32_t)(int16_t)velocity << VELOCITY_TO_FIXED_SHIFT);
  m68k_flags_logic32(c, step);
  /* asl of a sign-extended word by 8 never changes the sign, so V stays 0 and C/X get the sign bit. */
  c->c = c->x = (uint8_t)((int16_t)velocity < 0);
  return step;
}

static uint32_t add_fixed(struct cpu *c, uint32_t field, uint32_t step)
{
  uint32_t old = rd32(c->a[0] + field);
  uint32_t sum = old + step;
  wr32(c->a[0] + field, sum);
  m68k_flags_add32(c, step, old, sum);
  return sum;
}

void hand_01DDD4(struct cpu *c)
{
  SYNC(0x01DDD4);

  c->d[1] = velocity_to_fixed(c, (uint16_t)object_slot_velocity_x_read(c->a[0]));
  add_fixed(c, screen_space_object_layout_screen_x_fixed, c->d[1]);
  c->d[2] = velocity_to_fixed(c, (uint16_t)object_slot_velocity_y_read(c->a[0]));
  CHARGE(84 + 28 + (56 + 112) + 168 + 84 + 28 + (56 + 112));
  SYNC(0x01DDE8);

  add_fixed(c, screen_space_object_layout_screen_y_fixed, c->d[2]);
  uint16_t screen_x = (uint16_t)rd16(c->a[0] + screen_space_object_layout_screen_x_fixed);
  uint16_t screen_y = (uint16_t)rd16(c->a[0] + screen_space_object_layout_screen_y_fixed);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | screen_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | screen_y;
  m68k_flags_move16(c, screen_y);
  object_slot_screen_x_write(c->a[0], screen_x);
  object_slot_screen_y_write(c->a[0], screen_y);
  CHARGE(168 + 84 + 84 + (84 + 56) + 112);
  m68k_rts(c);
}
