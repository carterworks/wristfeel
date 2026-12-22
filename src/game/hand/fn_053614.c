#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TARGET_COUNT 4
#define POINTER_BYTES 4

static uint16_t distance_from(struct cpu *c, uint16_t own, uint16_t other, int *clocks)
{
  uint16_t distance = (uint16_t)(own - other);
  m68k_flags_sub16(c, other, own, distance);
  if ((int16_t)own < (int16_t)other) {
    uint16_t negated = (uint16_t)-distance;
    m68k_flags_sub16(c, distance, 0, negated);
    *clocks += 56 + 28;
    return negated;
  }
  *clocks += 70;
  return distance;
}

static int within(struct cpu *c, uint16_t distance, uint8_t own_half, uint8_t other_half)
{
  uint8_t reach = (uint8_t)(own_half + other_half);
  m68k_flags_add8(c, other_half, own_half, reach);
  c->d[3] = reach;
  m68k_flags_cmp16(c, distance, reach, (uint16_t)(reach - distance));
  return (int16_t)reach >= (int16_t)distance;
}

void hand_053614(struct cpu *c)
{
  SYNC(0x053614);
  c->d[0] = 0;
  m68k_flags_move32(c, 0);
  c->a[2] = (uint32_t)(int32_t)(int16_t)routine_ec_target_objects;
  int clocks = 28 + 56;
  for (;;) {
    CHARGE(clocks);
    SYNC(0x05361A);
    uint32_t slot = c->a[2];
    uint32_t target = rd32(slot);
    c->a[1] = target;
    c->a[2] = slot + POINTER_BYTES;
    uint32_t pointer = rd32(slot);
    m68k_flags_logic32(c, pointer);
    clocks = 84 + 112;
    if (pointer != 0) {
      uint32_t self = c->a[0];
      uint16_t own_x = level_object_x_read(self);
      uint16_t own_y = level_object_y_read(self);
      clocks += 56 + 84 + 84 + 84;
      uint16_t target_x = level_object_x_read(target);
      uint16_t distance_x = distance_from(c, own_x, target_x, &clocks);
      c->d[1] = (c->d[1] & 0xFFFF0000u) | distance_x;
      clocks += 84;
      uint16_t target_y = level_object_y_read(target);
      uint16_t distance_y = distance_from(c, own_y, target_y, &clocks);
      c->d[2] = (c->d[2] & 0xFFFF0000u) | distance_y;
      CHARGE(clocks);
      SYNC(0x05363A);

      self = c->a[0];
      target = c->a[1];
      uint8_t own_width = object_size_bytes_size_b_high_read(self);
      uint8_t target_width = object_size_bytes_size_b_high_read(target);
      clocks = 28 + 84 + 84 + 28;
      if (!within(c, (uint16_t)c->d[1], own_width, target_width)) {
        clocks += 70;
      } else {
        uint8_t own_height = object_size_bytes_size_b_low_read(self);
        uint8_t target_height = object_size_bytes_size_b_low_read(target);
        clocks += 56 + 28 + 84 + 84 + 28;
        if (!within(c, (uint16_t)c->d[2], own_height, target_height)) {
          clocks += 70;
        } else {
          uint8_t hit_bit = (uint8_t)(1u << (c->d[0] & 7));
          uint8_t hits = rd8(routine_ec_hit_bits);
          c->z = (uint8_t)((hits & hit_bit) == 0);
          wr8(routine_ec_hit_bits, (uint8_t)(hits | hit_bit));
          clocks += 56 + 112;
        }
      }
    } else {
      clocks += 70;
    }
    uint16_t counted = (uint16_t)((uint16_t)c->d[0] + 1);
    m68k_flags_add16(c, 1, (uint16_t)c->d[0], counted);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | counted;
    m68k_flags_cmp16(c, TARGET_COUNT, counted, (uint16_t)(counted - TARGET_COUNT));
    clocks += 28 + 56;
    if ((int16_t)counted >= TARGET_COUNT) {
      clocks += 56 + 112;
      CHARGE(clocks);
      m68k_rts(c);
      return;
    }
    clocks += 70;
  }
}
