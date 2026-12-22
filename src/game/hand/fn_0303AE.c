#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SEQUENCE_COMMAND_SHORT_ADDRESS 0xE02B
#define FINAL_CUE 0x1C
#define FINAL_SUBSTATE 4
#define PATTERN_CUE 1
#define PATTERN_STEP_MASK 7

void hand_0303AE(struct cpu *c)
{
  SYNC(0x0303AE);
  uint32_t self = c->a[0];
  c->a[1] = (uint32_t)(int32_t)(int16_t)SEQUENCE_COMMAND_SHORT_ADDRESS;
  uint8_t cue = sound_state_layout_sequence_command_state_read(sound_state);
  c->d[0] = cue;
  m68k_flags_move8(c, cue);
  if (cue == 0) {
    CHARGE(70 + 56 + 28 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  sound_state_layout_sequence_command_state_write(sound_state, 0);
  m68k_flags_cmp8(c, FINAL_CUE, cue, (uint8_t)(cue - FINAL_CUE));
  CHARGE(70 + 56 + 28 + 56 + 56 + 84 + 56);
  if (cue == FINAL_CUE) {
    level_object_substate_write(self, FINAL_SUBSTATE);
    CHARGE(56 + 112);
  } else {
    CHARGE(70);
  }
  uint16_t cue_index = (uint16_t)(cue - 1);
  c->d[0] = cue_index;
  uint8_t cue_value = rd8(routine_460_cue_value_table + cue_index);
  c->d[1] = cue_value;
  c->a[1] = (uint32_t)(int32_t)(int16_t)routine_460_cue_pattern;
  m68k_flags_sub16(c, 1, cue, cue_index);
  m68k_flags_cmp16(c, PATTERN_CUE, cue_value, (uint16_t)(cue_value - PATTERN_CUE));
  CHARGE(28 + 28 + 98 + 56 + 56);
  if (cue_value == PATTERN_CUE) {
    CHARGE(56);
    SYNC(0x03044A);
    self = c->a[0];
    routine_460_object_cue_started_write(self, 1);
    uint8_t step = routine_460_object_pattern_step_read(self);
    uint16_t step_index = (uint16_t)(step & PATTERN_STEP_MASK);
    uint8_t pattern_offset = rd8(routine_460_pattern_offset_table + step_index);
    uint32_t pattern = rd32(routine_460_pattern_table + pattern_offset);
    c->d[0] = pattern;
    wr32(c->a[1], pattern);
    uint8_t next_step = (uint8_t)(routine_460_object_pattern_step_read(self) + 1);
    routine_460_object_pattern_step_write(self, next_step);
    m68k_flags_add8(c, 1, (uint8_t)(next_step - 1), next_step);
    CHARGE(112 + 84 + 56 + 98 + 126 + 84 + 112);
  } else {
    CHARGE(70);
  }
  SYNC(0x030466);

  self = c->a[0];
  uint32_t cue_pattern = c->a[1];
  routine_460_cue_pattern_layout_cue_value_write(cue_pattern, (uint8_t)c->d[1]);
  uint8_t started = routine_460_object_cue_started_read(self);
  m68k_flags_logic8(c, started);
  if (started) {
    CHARGE(84 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }
  wr32(cue_pattern, 0);
  m68k_flags_move32(c, 0);
  CHARGE(84 + 84 + 56 + 140 + 112);
  m68k_rts(c);
}
