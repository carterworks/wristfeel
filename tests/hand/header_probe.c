#include "m68k_hand.h"

static void probe_callee(struct cpu *c)
{
  m68k_rts(c);
}

void probe(struct cpu *c)
{
  SYNC(0x001000);
  CHARGE(28);
  CHARGE(-14);
  m68k_flags_move8(c, c->d[0]);
  m68k_flags_move16(c, c->d[0]);
  m68k_flags_move32(c, c->d[0]);
  m68k_flags_logic8(c, c->d[0]);
  m68k_flags_logic16(c, c->d[0]);
  m68k_flags_logic32(c, c->d[0]);
  m68k_flags_add8(c, 1, 2, 3);
  m68k_flags_add16(c, 1, 2, 3);
  m68k_flags_add32(c, 1, 2, 3);
  m68k_flags_sub8(c, 1, 2, 3);
  m68k_flags_sub16(c, 1, 2, 3);
  m68k_flags_sub32(c, 1, 2, 3);
  m68k_flags_cmp8(c, 1, 2, 3);
  m68k_flags_cmp16(c, 1, 2, 3);
  m68k_flags_cmp32(c, 1, 2, 3);
  if (m68k_cc_t(c) && m68k_cc_f(c) && m68k_cc_hi(c) && m68k_cc_ls(c)
      && m68k_cc_cc(c) && m68k_cc_cs(c) && m68k_cc_ne(c) && m68k_cc_eq(c)
      && m68k_cc_vc(c) && m68k_cc_vs(c) && m68k_cc_pl(c) && m68k_cc_mi(c)
      && m68k_cc_ge(c) && m68k_cc_lt(c) && m68k_cc_gt(c) && m68k_cc_le(c)) {
    m68k_rts(c);
    return;
  }
  if (!m68k_call(c, probe_callee, 0x001010u)) return;
  if (!m68k_call_indirect(c, 0x001020u, 0x001004u, 0x001012u)) return;
  m68k_jump_to(c, c->a[0], 0x001006u);
}
