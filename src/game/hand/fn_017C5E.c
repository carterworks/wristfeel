#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PAD_RIGHT 0x08
#define PAD_LEFT 0x04

static uint32_t with_low_word(uint32_t reg, uint16_t value)
{
  return (reg & 0xFFFF0000u) | value;
}

static uint32_t with_low_byte(uint32_t reg, uint8_t value)
{
  return (reg & 0xFFFFFF00u) | value;
}

static uint8_t held_bit(uint8_t mask)
{
  return (uint8_t)(pad_state_bytes_held_read(pad1_state) & mask);
}

void hand_017C5E(struct cpu *c)
{
  SYNC(0x017C5E);
  uint8_t turn_max = level_start_position_layout_turn_speed_max_read(level_start_position);
  uint8_t turn_min = level_start_position_layout_turn_speed_min_read(level_start_position);
  c->d[5] = turn_max;
  c->d[6] = turn_min;
  uint8_t direction = turn_direction_read();
  c->d[0] = with_low_byte(c->d[0], direction);
  m68k_flags_move8(c, direction);
  int turned_left = (int8_t)direction < 0;
  CHARGE(28 + 28 + 112 + 112 + 84);
  SYNC(0x017C72);
  direction = (uint8_t)c->d[0];
  int stepping_down;
  uint8_t bound;
  if (turned_left) {
    uint16_t negative_max = (uint16_t)-(uint16_t)c->d[5];
    uint16_t negative_min = (uint16_t)-(uint16_t)c->d[6];
    c->d[5] = with_low_word(c->d[5], negative_max);
    c->d[6] = with_low_word(c->d[6], negative_min);
    m68k_flags_sub16(c, (uint16_t)turn_min, 0, negative_min);
    uint8_t right_held = held_bit(PAD_RIGHT);
    c->z = (uint8_t)(right_held == 0);
    if (right_held) {
      stepping_down = 1;
      bound = (uint8_t)negative_max;
      CHARGE(56 + 28 + 28 + 112 + 70);
    } else {
      uint8_t left_held = held_bit(PAD_LEFT);
      c->z = (uint8_t)(left_held == 0);
      if (!left_held) {
        CHARGE(56 + 28 + 28 + 112 + 56 + 112 + 56 + 112);
        m68k_rts(c);
        return;
      }
      stepping_down = 0;
      bound = (uint8_t)negative_min;
      CHARGE(56 + 28 + 28 + 112 + 56 + 112 + 70);
    }
  } else {
    uint8_t left_held = held_bit(PAD_LEFT);
    c->z = (uint8_t)(left_held == 0);
    if (left_held) {
      stepping_down = 0;
      bound = (uint8_t)c->d[5];
      CHARGE(70 + 112 + 70);
    } else {
      uint8_t right_held = held_bit(PAD_RIGHT);
      c->z = (uint8_t)(right_held == 0);
      if (!right_held) {
        CHARGE(70 + 112 + 56 + 112 + 56 + 112);
        m68k_rts(c);
        return;
      }
      stepping_down = 1;
      bound = (uint8_t)c->d[6];
      CHARGE(70 + 112 + 56 + 112 + 70);
    }
  }
  uint8_t stepped;
  int past_bound;
  if (stepping_down) {
    stepped = (uint8_t)(direction - 1);
    m68k_flags_sub8(c, 1, direction, stepped);
    past_bound = (int8_t)stepped < (int8_t)bound;
  } else {
    stepped = (uint8_t)(direction + 1);
    m68k_flags_add8(c, 1, direction, stepped);
    past_bound = (int8_t)stepped > (int8_t)bound;
  }
  m68k_flags_cmp8(c, bound, stepped, (uint8_t)(stepped - bound));
  if (past_bound) {
    stepped = bound;
    CHARGE(28 + 28 + 56 + 28 + 84 + 112);
  } else {
    CHARGE(28 + 28 + 70 + 84 + 112);
  }
  c->d[0] = with_low_byte(c->d[0], stepped);
  turn_direction_write(stepped);
  m68k_flags_move8(c, stepped);
  m68k_rts(c);
}
