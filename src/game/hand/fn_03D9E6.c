#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WAVE_ROW_BYTES 0x18u

void hand_03D9E6(struct cpu *c)
{
  SYNC(0x03D9E6);
  uint8_t hold = formation_hold_read();
  if (hold == 0) {
    m68k_flags_logic8(c, hold);
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint32_t object = c->a[0];
  uint16_t index = rd16(object + routine_5dc_object_spawn_index);
  uint32_t entry = formation_offset_table + (uint32_t)(int16_t)(uint16_t)(index << 2);
  c->a[2] = entry;

  uint16_t x = (uint16_t)(rd16(entry + formation_offset_x) + rd16(anchor_x_fixed));
  wr16(object + object_slot_position_x, x);

  uint16_t offset_y = rd16(entry + formation_offset_y);
  uint16_t anchor_y = rd16(anchor_y_fixed);
  uint16_t base_y = (uint16_t)(offset_y + anchor_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | base_y;
  uint16_t sync_index = rd16(object + routine_5dc_object_spawn_index);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | sync_index;
  m68k_flags_move16(c, sync_index);
  /* the add.w of anchor_y_fixed is the last instruction before the sync that sets X */
  c->x = (uint8_t)(((uint32_t)offset_y + anchor_y) >> 16);
  CHARGE(84 + 56 + 84 + 84 + 70 + 56 + 84 + 84 + 84 + 84 + 84 + 84);
  SYNC(0x03DA12);

  uint32_t row = (uint32_t)((int32_t)(int16_t)(c->d[1] & 0xFFFFu) * (int32_t)WAVE_ROW_BYTES);
  uint16_t wave_index = (uint16_t)(row + formation_wave_phase_read());
  uint16_t wave_y =
      (uint16_t)(int16_t)(int8_t)rd8(formation_wave_y_table + (uint32_t)(int16_t)wave_index);
  c->d[1] = (row & 0xFFFF0000u) | wave_y;
  base_y = (uint16_t)(c->d[0] & 0xFFFFu);
  uint16_t y = (uint16_t)(base_y + wave_y);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  wr16(c->a[0] + object_slot_position_y, y);
  m68k_flags_move16(c, y);
  /* add.w d1,d0 is the last instruction that sets X */
  c->x = (uint8_t)(((uint32_t)base_y + wave_y) >> 16);
  /* muls.w #0x18 takes 4 cycles beyond its base: 0x18 with a 0 appended has two 0/1 transitions. */
  CHARGE(294 + 28 + 84 + 98 + 28 + 28 + 84 + 112);
  m68k_rts(c);
}
