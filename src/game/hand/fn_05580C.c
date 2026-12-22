#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LOW_NIBBLE 0x0F
#define HIGH_NIBBLE 0xF0
#define SLOT_ROTATE_RIGHT 5
#define BIT_NUMBER_MASK 7

void hand_05580C(struct cpu *c)
{
  SYNC(0x05580C);

  uint32_t object = c->a[0];
  uint8_t operand = rd8(c->a[2]);
  c->a[2] += 1;
  uint8_t step_count = operand & LOW_NIBBLE;
  uint8_t slot_nibble = operand & HIGH_NIBBLE;
  script_object_slot_nibble_write(object, slot_nibble);
  script_object_step_count_write(object, step_count);
  c->d[2] = (c->d[2] & 0xFFFFFF00u) | step_count;

  uint8_t rotated =
      (uint8_t)((slot_nibble >> SLOT_ROTATE_RIGHT) | (slot_nibble << (8 - SLOT_ROTATE_RIGHT)));
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | rotated;
  m68k_flags_move8(c, rotated);
  /* ror leaves the last bit rotated out, the new bit 7, in C; X is untouched. */
  c->c = (uint8_t)(rotated >> 7);

  uint8_t slot_bit = (uint8_t)(1u << (rotated & BIT_NUMBER_MASK));
  uint8_t slots = level_scene_slot_bits_read();
  level_scene_slot_bits_write((uint8_t)(slots | slot_bit));
  c->z = (uint8_t)((slots & slot_bit) == 0);

  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);
  CHARGE(70 + 56 + 28 + 56 + 56 + 84 + 84 + 42 + 70 + 112 + 140 + 112);
  m68k_rts(c);
}
