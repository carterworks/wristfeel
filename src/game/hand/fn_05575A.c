#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COUNT_MASK 0x0FFFu
#define ROW_MASK 0xF000u
#define PHASE_MASK 0x7u
#define ROW_ROTATE 7

void hand_05575A(struct cpu *c)
{
  SYNC(0x05575A);

  uint32_t effect = c->a[3];
  uint32_t target = c->a[2];
  uint16_t effect_word = rd16(effect);
  uint16_t count = (uint16_t)(effect_word & COUNT_MASK);
  uint16_t row = (uint16_t)(effect_word & ROW_MASK);
  uint16_t remaining = (uint16_t)(count - 1u);
  m68k_flags_sub16(c, 1, count, remaining);
  CHARGE(56 + 28 + 56 + 56 + 28);
  if (remaining != 0) {
    CHARGE(70);
  } else {
    uint8_t flag_bit = (uint8_t)(1u << (c->d[2] & 7u));
    uint8_t flags = scene_flags_read();
    c->z = (uint8_t)((flags & flag_bit) == 0);
    scene_flags_write((uint8_t)(flags & ~flag_bit));
    CHARGE(56 + 112);
  }

  uint16_t stored = (uint16_t)(remaining | row);
  wr16(effect, stored);
  uint16_t phase = (uint16_t)(stored & PHASE_MASK);
  uint16_t rotated_row = (uint16_t)((row << ROW_ROTATE) | (row >> (16 - ROW_ROTATE)));
  c->d[1] = (c->d[1] & 0xFFFF0000u) | rotated_row;
  uint16_t index = (uint16_t)(phase + rotated_row);
  int8_t offset = (int8_t)rd8(level_scene_shake_offset_table + (uint32_t)(int32_t)(int16_t)index);
  uint16_t extended = (uint16_t)(int16_t)offset;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | extended;
  uint16_t value = rd16(target);
  uint16_t moved = (uint16_t)(value + extended);
  wr16(target, moved);
  m68k_flags_add16(c, extended, value, moved);
  CHARGE(28 + 56 + 56 + 42 + 98 + 28 + 98 + 28 + 84 + 112);
  m68k_rts(c);
}
