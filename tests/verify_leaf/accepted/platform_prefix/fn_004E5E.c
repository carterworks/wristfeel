#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VDP_REGISTER_COUNT 19
#define VDP_REGISTER_TABLE 0x00004E7Eu
#define VDP_PAL_FLAG_BIT 0x08u
#define VDP_SHADOW_PAL_FLAG_BYTE 3
#define IS_PAL 0xFFFFFFu

void hand_004E5E(struct cpu *c)
{
  SYNC(0x004E5E);

  c->a[1] = VDP_REGISTER_TABLE;
  /* lea sign-extends the 16-bit operand: a2 holds FFFFEA44, not 00FFEA44 */
  c->a[2] = 0xFFFF0000u | vdp_register_shadow;
  c->d[7] = VDP_REGISTER_COUNT - 1;
  m68k_flags_move32(c, c->d[7]);
  CHARGE(56 + 56 + 28);

  uint32_t remaining = VDP_REGISTER_COUNT - 1;
  for (;;) {
    SYNC(0x004E68);
    uint32_t register_word = rd16(c->a[1]);
    c->a[1] += 2;
    wr16(c->a[2], register_word);
    c->a[2] += 2;
    m68k_flags_move16(c, register_word);
    int more = remaining != 0;
    remaining = (remaining - 1) & 0xFFFFu;
    c->d[7] = remaining;
    CHARGE(84 + 84 + (more ? -14 : 14));
    if (!more) break;
  }

  uint32_t pal_flag = rd8(IS_PAL);
  m68k_flags_logic8(c, pal_flag);
  CHARGE(84);

  if (pal_flag != 0) {
    uint32_t shadow_byte =
        rd8(vdp_register_shadow + VDP_SHADOW_PAL_FLAG_BYTE);
    c->z = (uint8_t)((shadow_byte & VDP_PAL_FLAG_BIT) == 0);
    wr8(vdp_register_shadow + VDP_SHADOW_PAL_FLAG_BYTE,
        (uint8_t)(shadow_byte | VDP_PAL_FLAG_BIT));
    CHARGE(70 + 14 + 140);
  } else {
    CHARGE(70);
  }

  CHARGE(112);
  m68k_rts(c);
}
