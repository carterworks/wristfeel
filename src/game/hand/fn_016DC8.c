#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEAR_MARGIN 0x20
#define FAR_MARGIN 0x60
#define STATE_AT_TARGET 0x0904

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static void enter_state_at_target(struct cpu *c, uint32_t player)
{
  wr16(player + level_object_state, STATE_AT_TARGET);
  m68k_flags_move16(c, STATE_AT_TARGET);
}

void hand_016DC8(struct cpu *c)
{
  SYNC(0x016DC8);

  uint32_t player = c->a[0];
  uint16_t pan_mode = level_pan_mode_read();
  m68k_flags_move16(c, pan_mode);
  if (pan_mode == 0) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  if ((int16_t)pan_mode < 0) {
    c->d[5] = FAR_MARGIN;
    m68k_flags_move32(c, FAR_MARGIN);
    CHARGE(112 + 84 + 70 + 28 + 70);
  } else {
    c->d[5] = NEAR_MARGIN;
    uint16_t pan_speed = level_pan_speed_read();
    m68k_flags_move16(c, pan_speed);
    if ((int16_t)pan_speed < 0) {
      uint16_t target = level_pan_target_x_read();
      uint16_t far_edge = (uint16_t)(target + NEAR_MARGIN);
      c->d[0] = with_low_word(c->d[0], far_edge);
      uint16_t x = level_object_x_read(player);
      c->d[1] = with_low_word(c->d[1], x);
      m68k_flags_add16(c, NEAR_MARGIN, target, far_edge);
      m68k_flags_cmp16(c, far_edge, x, (uint16_t)(x - far_edge));
      if (x > far_edge) {
        CHARGE(112 + 84 + 56 + 28 + 112 + 70 + 112 + 28 + 84 + 28 + 70 + 112);
        m68k_rts(c);
        return;
      }
      enter_state_at_target(c, player);
      CHARGE(112 + 84 + 56 + 28 + 112 + 70 + 112 + 28 + 84 + 28 + 56 + 70 + 112 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(112 + 84 + 56 + 28 + 112 + 56);
  }

  uint16_t margin = (uint16_t)c->d[5];
  uint16_t target = level_pan_target_x_read();
  uint16_t near_edge = (uint16_t)(target - margin);
  c->d[0] = with_low_word(c->d[0], near_edge);
  uint16_t x = level_object_x_read(player);
  c->d[1] = with_low_word(c->d[1], x);
  m68k_flags_sub16(c, margin, target, near_edge);
  m68k_flags_cmp16(c, near_edge, x, (uint16_t)(x - near_edge));
  if (x < near_edge) {
    CHARGE(112 + 28 + 84 + 28 + 70 + 112);
    m68k_rts(c);
    return;
  }
  enter_state_at_target(c, player);
  CHARGE(112 + 28 + 84 + 28 + 56 + 70 + 112 + 112);
  m68k_rts(c);
}
