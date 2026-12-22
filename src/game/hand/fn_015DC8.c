#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_015DC8(struct cpu *c)
{
  SYNC(0x015DC8);

  level_effect_mode_write(0x06);
  level_effect_speed_write(0x40);
  level_scroll_delta_write(0x0C00);
  m68k_flags_move16(c, 0x0C00);
  CHARGE(112 + 112 + 112);
  SYNC(0x015DDA);

  scene_start_timer_write(0);
  dma_upload_a_index_write(0xFF);
  dma_upload_b_index_write(0xFF);
  object_anim_previous_write(0);
  level_end_state_write(0);
  level_script_state_write(0);
  level_frozen_write(0);
  uint8_t pal = is_pal_read();
  m68k_flags_logic8(c, pal);

  if (pal != 0) {
    CHARGE(112 + 6 * 140 + 84 + 70);
    SYNC(0x015E56);

    level_bound_x_span_write(0xC0);
    m68k_flags_move16(c, 0xC0);
    CHARGE(112);
    SYNC(0x015E5C);

    level_bound_y_span_write(0x30);
    level_bound_x_max_write(0x270);
    level_start_y_write(0x200);
    level_bound_y_max_write(0xE00);
    level_start_position_write(0x0E060F00u);
    level_bound_y_offset_write(0xFB80);
    uint32_t level = rd8(level_data_index);
    m68k_flags_cmp8(c, 0x1A, level, (level - 0x1A) & 0xFFu);
    if (level == 0x1A) {
      CHARGE(112 + 112 + 140 + 112 + 196 + 112 + 112 + 70 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(112 + 112 + 140 + 112 + 196 + 112 + 112 + 56);
    SYNC(0x015E8E);

    level = rd8(level_data_index);
    m68k_flags_cmp8(c, 0x1B, level, (level - 0x1B) & 0xFFu);
    if (level == 0x1B) {
      CHARGE(112 + 70 + 112);
      m68k_rts(c);
      return;
    }
    level_bound_y_offset_write(0xFC00);
    m68k_flags_move16(c, 0xFC00);
    CHARGE(112 + 56 + 112 + 112);
    m68k_rts(c);
    return;
  }

  CHARGE(112 + 6 * 140 + 84 + 56);
  SYNC(0x015E0E);

  level_bound_x_span_write(0xC0);
  m68k_flags_move16(c, 0xC0);
  CHARGE(112);
  SYNC(0x015E14);

  level_bound_y_span_write(0x30);
  level_bound_x_max_write(0x200);
  level_start_y_write(0x200);
  level_bound_y_max_write(0xE00);
  level_start_position_write(0x0C040D00u);
  level_bound_y_offset_write(0xFB80);
  uint32_t level = rd8(level_data_index);
  m68k_flags_cmp8(c, 0x1A, level, (level - 0x1A) & 0xFFu);
  if (level == 0x1A) {
    CHARGE(112 + 112 + 140 + 112 + 196 + 112 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(112 + 112 + 140 + 112 + 196 + 112 + 112 + 56);
  SYNC(0x015E46);

  level = rd8(level_data_index);
  m68k_flags_cmp8(c, 0x1B, level, (level - 0x1B) & 0xFFu);
  if (level == 0x1B) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  level_bound_y_offset_write(0xFC00);
  m68k_flags_move16(c, 0xFC00);
  CHARGE(112 + 56 + 112 + 112);
  m68k_rts(c);
}
