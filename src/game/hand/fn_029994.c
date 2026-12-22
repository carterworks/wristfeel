#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CHILD_COUNT 3
#define CHILD_ROUTINE 0x02D4
#define CHILD_SIGNALS 0x0101
#define MIDDLE_AREA 8
#define POSITION_GROUP_BYTES 0x10
#define POSITION_PAIR_BYTES 4
#define FRAME_PARITY_BIT 1
#define PAIR_SHIFT 2

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_029994(struct cpu *c)
{
  SYNC(0x029994);

  uint32_t parent = c->a[0];
  /* movea.w sign-extends the parent's word address, so a1 carries the high byte. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)parent;
  c->d[7] = CHILD_COUNT - 1;
  c->d[0] = with_low_word(c->d[0], 0);
  uint16_t pair_offset = (uint16_t)((frame_counter_read() & FRAME_PARITY_BIT) << PAIR_SHIFT);
  c->d[1] = with_low_word(c->d[1], pair_offset);
  c->x = 0;
  c->a[2] = routine_2c8_child_position_table;
  uint16_t area = player_area_index_read();
  m68k_flags_cmp16(c, MIDDLE_AREA, area, (uint16_t)(area - MIDDLE_AREA));
  unsigned clocks = 28 + 28 + 56 + 84 + 56 + 70 + 84 + 112;
  if ((int16_t)area < MIDDLE_AREA) {
    clocks += 70;
  } else if (area == MIDDLE_AREA) {
    c->a[2] += POSITION_GROUP_BYTES;
    clocks += 56 + 70 + 84;
  } else {
    c->a[2] += 2 * POSITION_GROUP_BYTES;
    clocks += 56 + 56 + 84 + 84;
  }
  CHARGE(clocks);

  for (;;) {
    SYNC(0x0299BE);
    uint32_t child = (uint32_t)(int32_t)(int16_t)object_slot_next_read(c->a[1]);
    c->a[1] = child;
    object_slot_routine_write(child, CHILD_ROUTINE);
    wr32(child + routine_2d4_object_x_limits, rd32(parent + routine_2c8_object_child_x_limits));
    uint32_t y_limits = rd32(parent + routine_2c8_object_child_y_limits);
    wr32(child + routine_2d4_object_y_limits, y_limits);
    m68k_flags_move32(c, y_limits);
    CHARGE(84 + 84 + 196 + 196);

    SYNC(0x0299D2);
    object_slot_signal_flags_write(child, CHILD_SIGNALS);
    uint16_t part = (uint16_t)c->d[0];
    routine_2d4_object_part_index_write(child, (uint8_t)part);
    uint32_t pair = c->a[2] + (uint32_t)(int32_t)(int16_t)c->d[1];
    wr16(child + object_slot_position_x, rd16(pair + position_pair_x));
    wr16(child + object_slot_position_y, rd16(pair + position_pair_y));
    c->d[0] = with_low_word(c->d[0], part + 1u);
    uint16_t offset = (uint16_t)c->d[1];
    uint16_t next_offset = (uint16_t)(offset + POSITION_PAIR_BYTES);
    c->d[1] = with_low_word(c->d[1], next_offset);
    m68k_flags_add16(c, POSITION_PAIR_BYTES, offset, next_offset);
    uint16_t count = (uint16_t)((c->d[7] & 0xFFFFu) - 1u);
    c->d[7] = with_low_word(c->d[7], count);
    if (count == 0xFFFFu) {
      CHARGE(112 + 84 + 154 + 154 + 28 + 28 + 98 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(112 + 84 + 154 + 154 + 28 + 28 + 70);
  }
}
