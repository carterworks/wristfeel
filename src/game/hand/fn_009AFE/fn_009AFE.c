#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VARIANT_LEVEL_FLAGS 0x11
#define CLEARED_LONGS 3
#define LEADING_PRESETS 4
#define LEADING_PRESET 0x000F0000u
#define PRESETS_BEFORE_SYNC 7
#define LAST_PRESET_STEP 7

static uint32_t preset_value(int index)
{
  if (index < LEADING_PRESETS) {
    return LEADING_PRESET;
  }
  return (uint32_t)(index - LEADING_PRESETS) << 16;
}

static int preset_step(int index)
{
  return index - LEADING_PRESETS;
}

static void store_presets(struct cpu *c, int first, int end)
{
  int stored = 0;
  for (int index = first; index < end; index++) {
    wr32(c->a[1], preset_value(index));
    c->a[1] += 4;
    stored++;
  }
  m68k_flags_move32(c, preset_value(end - 1));
  CHARGE(stored * 140);
}

static int presets_end(void)
{
  int index = PRESETS_BEFORE_SYNC;
  while (preset_step(index) <= LAST_PRESET_STEP)
    index++;
  return index;
}

void hand_009AFE(struct cpu *c)
{
  SYNC(0x009AFE);

  uint32_t cleared_long = level_spawn_cleared_longs;
  for (int cleared = 0; cleared < CLEARED_LONGS; cleared++) {
    wr32(cleared_long, 0);
    cleared_long += 4;
  }
  m68k_flags_move32(c, 0);
  wr16(level_flags, 0);
  wr16(level_script_timer, 0);
  uint8_t variant = level_init_variant_read();
  m68k_flags_move8(c, variant);
  CHARGE(168 + 168 + 168 + 112 + 112 + 84);
  if (variant != 0) {
    wr16(level_flags, VARIANT_LEVEL_FLAGS);
    m68k_flags_move16(c, VARIANT_LEVEL_FLAGS);
    CHARGE(56 + 112);
  } else {
    CHARGE(70);
  }

  SYNC(0x009B2E);
  /* lea of an absolute short address sign-extends it, so a1 carries the high byte. */
  c->a[1] = (uint32_t)(int32_t)(int16_t)level_spawn_preset_longs;
  CHARGE(56);
  store_presets(c, 0, PRESETS_BEFORE_SYNC);

  SYNC(0x009B5C);
  store_presets(c, PRESETS_BEFORE_SYNC, presets_end());
  wr16(palette_cycle_mode, 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 112);
  m68k_rts(c);
}
