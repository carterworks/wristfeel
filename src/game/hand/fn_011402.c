#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STEP_LATCH_BIT 0x01
#define PALETTE_LINE_MASK 0x6000
#define PALETTE_LINE_3 0x6000
#define RECOLOURED_LIST_COUNT 6
#define NEXT_STEP 1

static uint32_t sign_extend_word(uint16_t word) { return (uint32_t)(int32_t)(int16_t)word; }

static uint16_t put_on_palette_line_3(struct cpu *c, uint32_t object)
{
  uint16_t tile_base = object_slot_tile_base_read(object);
  tile_base = (uint16_t)((tile_base & ~PALETTE_LINE_MASK) | PALETTE_LINE_3);
  object_slot_tile_base_write(object, tile_base);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | tile_base;
  m68k_flags_move16(c, tile_base);
  return tile_base;
}

void hand_011402(struct cpu *c)
{
  SYNC(0x011402);

  uint8_t latch = rd8(scene_2_wave_amplitude);
  wr8(scene_2_wave_amplitude, (uint8_t)(latch | STEP_LATCH_BIT));
  if (!(latch & STEP_LATCH_BIT)) {
    c->z = 1;
    CHARGE(70 + 140 + 70 + 112);
    m68k_rts(c);
    return;
  }
  scene_2_wave_amplitude_write(0);

  c->a[1] =
      sign_extend_word((uint16_t)(object_list_heads + object_list_heads_layout_routine_b8_list));
  c->a[6] = sign_extend_word(rd16(c->a[1]));
  put_on_palette_line_3(c, c->a[6]);

  c->a[1] =
      sign_extend_word((uint16_t)(object_list_heads + object_list_heads_layout_routine_bc_list));
  c->a[6] = sign_extend_word(rd16(c->a[1]));
  c->d[7] = RECOLOURED_LIST_COUNT - 1;
  m68k_flags_move32(c, c->d[7]);
  CHARGE(70 + 140 + 56 + 112 + 56 + 56 + 84 + 56 + 56 + 84 + 56 + 56 + 28);

  for (;;) {
    SYNC(0x011446);

    put_on_palette_line_3(c, c->a[6]);
    c->a[6] = sign_extend_word(object_slot_next_read(c->a[6]));
    uint16_t remaining = (uint16_t)((uint16_t)c->d[7] - 1);
    c->d[7] = (c->d[7] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF) break;
    CHARGE(84 + 56 + 56 + 84 + 84 + 70);
  }
  scene_2_step_write(NEXT_STEP);
  m68k_flags_move16(c, NEXT_STEP);
  CHARGE(84 + 56 + 56 + 84 + 84 + 98 + 112 + 112);
  m68k_rts(c);
}
