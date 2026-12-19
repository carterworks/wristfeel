#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DIRECTION_BITS 0x0Fu
#define FAST_BUTTONS 0x70u
#define SLOW_SHIFT 10
#define FAST_SHIFT 12

static uint16_t shift_left(struct cpu *c, uint16_t value, unsigned count)
{
  uint16_t shifted = (uint16_t)(value << count);
  m68k_flags_logic16(c, shifted);
  c->c = c->x = (uint8_t)((value >> (16 - count)) & 1u);
  return shifted;
}

void hand_0155B2(struct cpu *c)
{
  SYNC(0x0155B2);

  uint32_t object = c->a[0];
  uint8_t held = pad_state_bytes_held_read(pad1_state);
  c->d[3] = (c->d[3] & 0xFFFFFF00u) | held;
  uint16_t entry_offset = (uint16_t)((held & DIRECTION_BITS) * position_pair_size);
  uint32_t entry = pad_direction_velocity_table + entry_offset;
  c->a[1] = pad_direction_velocity_table;
  uint16_t base_x = position_pair_x_read(entry);
  uint16_t base_y = position_pair_y_read(entry);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | base_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | base_y;
  int charge = 0;
  charge += 84 + 28 + 56 + 42 + 28 + 84 + 98 + 98 + 28 + 56;

  uint8_t fast = (uint8_t)(held & FAST_BUTTONS);
  c->d[3] = (c->d[3] & 0xFFFFFF00u) | fast;
  m68k_flags_logic8(c, fast);
  /* lsl.w #2 of a 4-bit value shifts out only zero bits, so X is clear. */
  c->x = 0;
  unsigned shift = SLOW_SHIFT;
  if (fast == 0) {
    charge += 70;
  } else {
    shift = FAST_SHIFT;
    m68k_flags_move32(c, FAST_SHIFT);
    charge += 56 + 28;
  }
  c->d[0] = shift;
  CHARGE(charge);

  SYNC(0x0155D6);
  /* A shift by a register count holds the bus for 2 clocks per bit, which moves the refresh deadline. */
  m68k_refresh_skip(c, 14 * shift);
  uint16_t velocity_x = shift_left(c, base_x, shift);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | velocity_x;
  CHARGE(42 + 14 * shift);

  SYNC(0x0155D8);
  m68k_refresh_skip(c, 14 * shift);
  uint16_t velocity_y = shift_left(c, base_y, shift);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | velocity_y;
  CHARGE(42 + 14 * shift);

  SYNC(0x0155DA);
  object_slot_velocity_x_write(object, velocity_x);
  object_slot_velocity_y_write(object, velocity_y);
  m68k_flags_move16(c, velocity_y);
  CHARGE(84 + 84 + 112);
  m68k_rts(c);
}
