#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PAD_TUNE_SCENE 0x11u
#define DRIFT_FRAME_MASK 0x3u
#define PAD_UP 0
#define PAD_DOWN 1
#define PAD_LEFT 2
#define PAD_RIGHT 3
#define PAD_C 5
#define PAD_A 6
#define TUNE_STEP 4

static int held(uint32_t pad_held_byte, int bit) { return (rd8(pad_held_byte) >> bit) & 1; }

static void step_field(struct cpu *c, uint32_t address, unsigned bits, int delta)
{
  uint32_t mask = bits == 8 ? 0xFFu : 0xFFFFu;
  uint32_t old = bits == 8 ? rd8(address) : rd16(address);
  uint32_t magnitude = (uint32_t)(delta < 0 ? -delta : delta);
  uint32_t result = (delta < 0 ? old - magnitude : old + magnitude) & mask;
  if (bits == 8)
    wr8(address, (uint8_t)result);
  else
    wr16(address, (uint16_t)result);
  if (delta < 0)
    m68k_flags_sub(c, magnitude, old, result, bits);
  else
    m68k_flags_add(c, magnitude, old, result, bits);
  /* addq and subq set X like C */
  c->x = c->c;
}

/* btst sets only Z, so N, V and C stay from the last addq or subq that ran. */
static void step_if_held(struct cpu *c, uint32_t pad_held_byte, int bit, uint32_t address,
                         unsigned bits, int delta)
{
  if (held(pad_held_byte, bit)) {
    step_field(c, address, bits, delta);
    CHARGE(112 + 56 + 112);
    return;
  }
  c->z = 1;
  CHARGE(112 + 70);
}

void hand_05E8DA(struct cpu *c)
{
  SYNC(0x05E8DA);
  uint32_t object = c->a[0];
  uint8_t scene = scene_id_read();
  if (scene != PAD_TUNE_SCENE) {
    uint16_t phase = (uint16_t)(frame_counter_read() & DRIFT_FRAME_MASK);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | phase;
    CHARGE(112 + 84 + 84 + 56);
    if (phase != 0) {
      m68k_flags_logic16(c, phase);
      CHARGE(70);
    } else {
      step_field(c, object + offset_source_object_offset_x, 8, 1);
      CHARGE(56 + 112);
    }
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  m68k_flags_cmp8(c, PAD_TUNE_SCENE, scene, 0);
  CHARGE(112 + 70);
  step_if_held(c, pad2_state, PAD_RIGHT, object + offset_source_object_pad_tuned_x, 16, -TUNE_STEP);
  SYNC(0x05E902);

  object = c->a[0];
  if (held(pad2_state, PAD_LEFT)) {
    c->z = 0;
    CHARGE(112 + 56);
    SYNC(0x05E90A);
    object = c->a[0];
    step_field(c, object + offset_source_object_pad_tuned_x, 16, TUNE_STEP);
    CHARGE(112);
  } else {
    c->z = 1;
    CHARGE(112 + 70);
  }
  step_if_held(c, pad2_state, PAD_UP, object + offset_source_object_pad_tuned_y, 16, TUNE_STEP);
  step_if_held(c, pad2_state, PAD_DOWN, object + offset_source_object_pad_tuned_y, 16, -TUNE_STEP);
  step_if_held(c, pad1_state, PAD_A, object + offset_source_object_pad_tuned_z, 16, TUNE_STEP);
  SYNC(0x05E932);

  object = c->a[0];
  step_if_held(c, pad1_state, PAD_C, object + offset_source_object_pad_tuned_z, 16, -TUNE_STEP);
  step_if_held(c, pad1_state, PAD_RIGHT, object + offset_source_object_offset_x, 8, 1);
  SYNC(0x05E94A);

  object = c->a[0];
  step_if_held(c, pad1_state, PAD_LEFT, object + offset_source_object_offset_x, 8, -1);
  step_if_held(c, pad1_state, PAD_UP, object + offset_source_object_offset_y, 8, 1);
  step_if_held(c, pad1_state, PAD_DOWN, object + offset_source_object_offset_y, 8, -1);
  CHARGE(112);
  m68k_rts(c);
}
