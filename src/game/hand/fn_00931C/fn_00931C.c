#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NO_AREA 0x0Eu
#define AREA_LONGS 14u

void hand_00931C(struct cpu *c)
{
  SYNC(0x00931C);
  player_area_previous_write(NO_AREA);
  uint8_t act = scene_act_read();
  if (act != 0) {
    m68k_flags_logic8(c, act);
    CHARGE(112 + 84 + 70);
    SYNC(0x009356);

    uint16_t area = player_area_index_read();
    c->d[0] = (c->d[0] & 0xFFFF0000u) | area;
    uint32_t flags = (uint32_t)(int16_t)area_state_flags;
    c->a[2] = flags;
    uint8_t initial_flag = rd8(area_state_flags_initial_table + (uint32_t)(int16_t)area);
    c->d[1] = (c->d[1] & 0xFFFFFF00u) | initial_flag;
    uint8_t flag = rd8(flags + (uint32_t)(int16_t)area);
    if (flag == 0) {
      m68k_flags_logic8(c, flag);
      CHARGE(84 + 56 + 98 + 98 + 70);
    } else {
      wr8(flags + (uint32_t)(int16_t)area, initial_flag);
      uint16_t offset = (uint16_t)(area << 2);
      c->d[0] = (c->d[0] & 0xFFFF0000u) | offset;
      uint32_t source = area_parameter_longs_initial_table + (uint32_t)(int16_t)offset;
      c->a[1] = source;
      uint32_t longs = (uint32_t)(int16_t)area_parameter_longs;
      c->a[2] = longs;
      uint32_t parameter = rd32(source);
      wr32(longs + (uint32_t)(int16_t)offset, parameter);
      m68k_flags_move32(c, parameter);
      /* lsl.w #2 is the last instruction before the sync that sets X */
      c->x = (uint8_t)((area >> 14) & 1);
      CHARGE(84 + 56 + 98 + 98 + 56 + 98 + 70 + 84 + 56 + 182);
    }
    SYNC(0x00937A);

    area = player_area_index_read();
    uint16_t word_offset = (uint16_t)(area + area);
    uint16_t shared = rd16(area_shared_value_table + (uint32_t)(int16_t)word_offset);
    wr16(gameplay_shared_value, shared);
    uint32_t swapped = (uint32_t)shared << 16;
    c->d[0] = swapped;
    wr32(effect_x_fixed, swapped);
    m68k_flags_move32(c, swapped);
    /* add.w d0,d0 is the last instruction that sets X */
    c->x = (uint8_t)(((uint32_t)area + area) >> 16);
    CHARGE(28 + 84 + 28 + 98 + 84 + 28 + 112 + 112);
    m68k_rts(c);
    return;
  }

  player_area_index_write(0);
  c->a[1] = area_parameter_longs_initial_table;
  c->a[2] = (uint32_t)(int16_t)area_parameter_longs;
  c->d[5] = (c->d[5] & 0xFFFF0000u) | (AREA_LONGS - 1);
  m68k_flags_move16(c, AREA_LONGS - 1);
  CHARGE(112 + 84 + 56 + 112 + 84 + 56 + 56);
  for (;;) {
    SYNC(0x00933C);
    uint32_t parameter = rd32(c->a[1]);
    wr32(c->a[2], parameter);
    c->a[1] += 4;
    c->a[2] += 4;
    m68k_flags_move32(c, parameter);
    uint16_t remaining = (uint16_t)((c->d[5] & 0xFFFFu) - 1);
    c->d[5] = (c->d[5] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) {
      CHARGE(140 + 98);
      break;
    }
    CHARGE(140 + 70);
  }

  uint32_t source = area_state_flags_initial_table;
  uint32_t flags = (uint32_t)(int16_t)area_state_flags;
  uint32_t last = 0;
  for (uint32_t offset = 0; offset < area_state_flags_initial_table_size; offset += 4) {
    last = rd32(source + offset);
    wr32(flags + offset, last);
  }
  c->a[1] = source + area_state_flags_initial_table_size;
  c->a[2] = flags + area_state_flags_initial_table_size;
  m68k_flags_move32(c, last);
  CHARGE(84 + 56 + 140 + 140 + 140 + 140 + 112);
  m68k_rts(c);
}
