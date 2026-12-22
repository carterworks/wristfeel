#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define QUAKE_MIN_X 0x40
#define QUAKE_MAX_X 0x80
#define SHAKE_BIT 0x08
#define SHAKE_WORD 0x1E
#define QUAKE_SOUND_MODE 2
#define QUAKE_TEMPO 0x1D
#define QUIET_SOUND_MODE 0
#define QUIET_TEMPO 0x0A
#define RANDOM_STEP_MASK 0x01FF
#define RANDOM_STEP_BIAS 0x00C0
#define STRENGTH_LIMIT 0x4000
#define STRENGTH_DECAY 0x0100

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_012DBC(struct cpu *c)
{
  SYNC(0x012DBC);

  wr16(camera_min_x, QUAKE_MIN_X);
  wr16(camera_max_x, QUAKE_MAX_X);
  uint8_t active = quake_active_read();
  m68k_flags_move8(c, active);
  /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
  uint32_t strength_base = (uint32_t)(int32_t)(int16_t)hud_tile_coord;
  if (active == 0) {
    CHARGE(70 + 112 + 112 + 84 + 56);

    SYNC(0x012E48);
    wr8(sound_state + sound_state_layout_mode, QUIET_SOUND_MODE);
    wr8(sound_state + sound_state_layout_tempo, QUIET_TEMPO);
    c->a[1] = strength_base;
    uint16_t strength = quake_strength_read();
    uint16_t lowered = (uint16_t)(strength - STRENGTH_DECAY);
    m68k_flags_sub16(c, STRENGTH_DECAY, strength, lowered);
    CHARGE(140 + 140 + 70 + 56 + 84 + 56);
    if ((int16_t)lowered < 0) {
      c->d[0] = 0;
      lowered = 0;
      CHARGE(56 + 28);
    } else {
      c->d[0] = with_low_word(c->d[0], lowered);
      CHARGE(70);
    }
    quake_strength_write(lowered);
    m68k_flags_move16(c, lowered);
    CHARGE(84 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70 + 112 + 112 + 84 + 70);

  SYNC(0x012E5A);
  uint8_t scene = scene_flags_read();
  scene_flags_write((uint8_t)(scene | SHAKE_BIT));
  camera_y_effect_word_write(SHAKE_WORD);
  wr8(sound_state + sound_state_layout_mode, QUAKE_SOUND_MODE);
  wr8(sound_state + sound_state_layout_tempo, QUAKE_TEMPO);
  c->a[1] = strength_base;
  uint16_t strength = quake_strength_read();
  uint16_t random = (uint16_t)rd16(random_value + random_value_layout_low_word_high_byte);
  uint16_t masked = (uint16_t)(random & RANDOM_STEP_MASK);
  uint16_t step = (uint16_t)(masked - RANDOM_STEP_BIAS);
  c->d[1] = with_low_word(c->d[1], step);
  uint16_t raised = (uint16_t)(strength + step);
  m68k_flags_add16(c, step, strength, raised);
  CHARGE(140 + 112 + 140 + 140 + 56 + 84 + 84 + 56 + 56 + 28);
  if ((int16_t)raised < 0) {
    c->d[0] = 0;
    raised = 0;
    m68k_flags_move32(c, 0);
    CHARGE(56 + 28);
  } else {
    c->d[0] = with_low_word(c->d[0], raised);
    CHARGE(70);
  }

  SYNC(0x012E90);
  m68k_flags_cmp16(c, STRENGTH_LIMIT, raised, (uint16_t)(raised - STRENGTH_LIMIT));
  if ((int16_t)raised > STRENGTH_LIMIT) {
    CHARGE(56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  quake_strength_write(raised);
  m68k_flags_move16(c, raised);
  CHARGE(56 + 56 + 84 + 112);
  m68k_rts(c);
}
