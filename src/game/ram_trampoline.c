#include "m68k.h"
#include "bus.h"

extern const uint8_t m68k_opcode_cycles[65536];

void ram_FFEA70(struct cpu *c)
{
  if (rd16(0xFFEA70) != 0x4EF9)
    m68k_trap(c, 0xFFEA70, "H-int trampoline is not a jmp abs.l");
  INSN(0xFFEA70, m68k_opcode_cycles[0x4EF9] * 7);
  c->pc = rd32(0xFFEA72) & 0xFFFFFF;
  c->jump_from = 0xFFEA70;
  c->jump_kind = 'j';
  __attribute__((musttail)) return m68k_jump(c);
}
