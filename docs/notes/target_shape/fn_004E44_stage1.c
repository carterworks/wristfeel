#include "m68k.h"
#include "m68k_hand.h"
#include "bus.h"

#define VDP_CONTROL_PORT 0x00C00004u
#define RAM_VDP_REGISTER_SHADOW 0xFFFFEA44u
#define VDP_REGISTER_COUNT 19

void vdp_write_register_shadow(struct cpu *c)
{
  SYNC(0x004E44);
  c->a[6] = VDP_CONTROL_PORT;
  m68k_flags_logic(c, VDP_REGISTER_COUNT - 1, 32);
  CHARGE(56 + 84 + 28);

  for (int sent = 0; sent < VDP_REGISTER_COUNT; sent++) {
    c->a[1] = RAM_VDP_REGISTER_SHADOW + 2 * sent;
    c->d[7] = VDP_REGISTER_COUNT - 1 - sent;
    SYNC(0x004E50);
    uint16_t register_word = rd16(RAM_VDP_REGISTER_SHADOW + 2 * sent);
    wr16(VDP_CONTROL_PORT, register_word);
    m68k_flags_logic(c, register_word, 16);
    int more = sent + 1 < VDP_REGISTER_COUNT;
    CHARGE(84 + (more ? 84 - 14 : 84 + 14));
  }

  c->a[1] = RAM_VDP_REGISTER_SHADOW + 2 * VDP_REGISTER_COUNT;
  c->d[7] = 0x0000FFFF;
  CHARGE(112);
  m68k_rts(c);
}
