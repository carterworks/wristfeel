#include "difftest.h"

static uint16_t add16(struct cpu *c, uint16_t dst, uint16_t src)
{
  uint32_t sum = (uint32_t)dst + (uint32_t)src;
  uint16_t result = (uint16_t)sum;
  c->x = c->c = (uint8_t)(sum > 0xFFFFu);
  c->n = (uint8_t)(result >> 15);
  c->z = (uint8_t)(result == 0);
  c->v = (uint8_t)(((dst ^ result) & (src ^ result)) >> 15);
  return result;
}

static void case_nop(struct cpu *c)
{
  c->pc = 0x1002;
}

static void case_moveq(struct cpu *c)
{
  c->d[0] = 5;
  c->n = 0;
  c->z = 0;
  c->v = 0;
  c->c = 0;
  c->pc = 0x1002;
}

static void case_move_w_to_mem(struct cpu *c)
{
  uint16_t value = (uint16_t)c->d[0];
  wr16(c->a[0], value);
  c->n = (uint8_t)(value >> 15);
  c->z = (uint8_t)(value == 0);
  c->v = 0;
  c->c = 0;
  c->pc = 0x1002;
}

static void case_add_w(struct cpu *c)
{
  uint16_t result = add16(c, (uint16_t)c->d[0], (uint16_t)c->d[1]);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | result;
  c->pc = 0x1002;
}

static void case_wrong_add(struct cpu *c)
{
  uint16_t result = add16(c, (uint16_t)c->d[0], (uint16_t)c->d[1]);
  c->c = 0;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | result;
  c->pc = 0x1002;
}

static void case_bra_short(struct cpu *c)
{
  c->pc = 0x1006;
}

static void case_rts(struct cpu *c)
{
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
}

static void case_trap0(struct cpu *c)
{
  m68k_trap(c, 0x1000, "trap #0");
}

static void case_bne_short_cycles(struct cpu *c)
{
  if (c->z) {
    /* Musashi gives back two cycles when a conditional branch is not taken. */
    c->cycles -= 2 * 7;
    c->pc = 0x1002;
  } else {
    c->pc = 0x1004;
  }
}

static void lsl_w_3(struct cpu *c)
{
  uint16_t value = (uint16_t)c->d[0];
  uint16_t result = (uint16_t)(value << 3);
  c->x = c->c = (uint8_t)((value >> 13) & 1);
  c->n = (uint8_t)(result >> 15);
  c->z = (uint8_t)(result == 0);
  c->v = 0;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | result;
  c->pc = 0x1002;
}

static void case_lsl_w_imm3_cycles(struct cpu *c)
{
  lsl_w_3(c);
  /* Two cycles for each of the three shifted bits, on top of the base cost. */
  c->cycles += 3 * 2 * 7;
}

static void case_lsl_w_imm3_wrong_extra(struct cpu *c)
{
  lsl_w_3(c);
  /* The data-dependent extra is deliberately left out so the cycle check must catch it. */
}

static void case_lsl_w_imm3_pending_cycles(struct cpu *c)
{
  lsl_w_3(c);
  /* The extra is charged only through the deferred counter, as generated code now does. */
  c->pending += 3 * 2 * 7;
}

static void case_lsl_w_imm3_pending_wrong_extra(struct cpu *c)
{
  lsl_w_3(c);
  /* One cycle too many through pending, so the cycle check must report a difference. */
  c->pending += 3 * 2 * 7 + 7;
}

static void set_move_w_flags(struct cpu *c, uint16_t value)
{
  c->n = (uint8_t)(value >> 15);
  c->z = (uint8_t)(value == 0);
  c->v = 0;
  c->c = 0;
}

static void set_move_l_flags(struct cpu *c, uint32_t value)
{
  c->n = (uint8_t)(value >> 31);
  c->z = (uint8_t)(value == 0);
  c->v = 0;
  c->c = 0;
}

static void case_move_w_from_mem(struct cpu *c)
{
  uint16_t value = rd16(c->a[0]);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | value;
  set_move_w_flags(c, value);
  c->pc = 0x1002;
}

static void case_move_w_from_mem_twice(struct cpu *c)
{
  (void)rd16(c->a[0]);
  /* The second read of the same address produces the right value but an extra bus cycle. */
  uint16_t value = rd16(c->a[0]);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | value;
  set_move_w_flags(c, value);
  c->pc = 0x1002;
}

static void case_move_l_to_mem(struct cpu *c)
{
  wr32(c->a[0], c->d[0]);
  set_move_l_flags(c, c->d[0]);
  c->pc = 0x1002;
}

static void case_move_l_to_mem_low_first(struct cpu *c)
{
  /* Both words reach the right addresses, but a plain long store puts the lower-address word first. */
  wr16(c->a[0] + 2, (uint16_t)c->d[0]);
  wr16(c->a[0], (uint16_t)(c->d[0] >> 16));
  set_move_l_flags(c, c->d[0]);
  c->pc = 0x1002;
}

static void case_clr_w_no_read(struct cpu *c)
{
  /* Musashi's CLR only writes; a real 68000 also reads the destination first. */
  wr16(c->a[0], 0);
  c->n = 0;
  c->z = 1;
  c->v = 0;
  c->c = 0;
  c->pc = 0x1002;
}

static void case_clr_w_with_read(struct cpu *c)
{
  /* The hardware read-modify-write pattern, which Musashi does not perform. */
  (void)rd16(c->a[0]);
  wr16(c->a[0], 0);
  c->n = 0;
  c->z = 1;
  c->v = 0;
  c->c = 0;
  c->pc = 0x1002;
}

static void case_move_b_odd_only_wrong(struct cpu *c)
{
  /* Correct for an even base, off by one for an odd base, so only --odd-addresses fails. */
  uint32_t addr = c->a[0];
  uint8_t value = rd8(addr + (addr & 1u));
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | value;
  c->n = (uint8_t)(value >> 7);
  c->z = (uint8_t)(value == 0);
  c->v = 0;
  c->c = 0;
  c->pc = 0x1002;
}

static void case_move_w_d0_d1_forces_imask7(struct cpu *c)
{
  /* Keeps the CCR right but forces mask 7, so only --vary-imask fails. */
  uint16_t value = (uint16_t)c->d[0];
  c->d[1] = (c->d[1] & 0xFFFF0000u) | value;
  set_move_w_flags(c, value);
  m68k_set_sr(c, (uint16_t)(0x2700u | m68k_get_ccr(c)));
  c->pc = 0x1002;
}

static void case_move_usp_to_a0(struct cpu *c)
{
  c->a[0] = c->usp;
  c->pc = 0x1002;
}

static void case_jsr_vector_area(struct cpu *c)
{
  /* JSR $8A00E2BE.l: the 24-bit target 0x00E2BE is inside the fake vector area,
   * where the old PC-only rule reported vector 175, yet no exception is taken. */
  wr32(c->a[7] - 4, 0x1006);
  c->a[7] -= 4;
  c->pc = 0x8A00E2BEu;
}

static void case_divu_by_zero_no_trap(struct cpu *c)
{
  /* The reference core raises the zero-divide exception; leaving the trap out
   * makes the outcome comparison report the missing exception. */
  c->pc = 0x1004;
}

static void case_move_a0_to_usp_wrong(struct cpu *c)
{
  /* One bit off from the value the oracle stores, so the usp comparison must catch it. */
  c->usp = c->a[0] ^ 1u;
  c->pc = 0x1002;
}

const struct difftest_case difftest_cases[] = {
  { "bne_short", "cycles", { 0x66, 0x02 }, 2, case_bne_short_cycles },
  { "lsl_w_imm3", "cycles", { 0xE7, 0x48 }, 2, case_lsl_w_imm3_cycles },
  { "lsl_w_imm3_wrong_extra", "cycles", { 0xE7, 0x48 }, 2, case_lsl_w_imm3_wrong_extra },
  { "lsl_w_imm3_pending", "cycles", { 0xE7, 0x48 }, 2, case_lsl_w_imm3_pending_cycles },
  { "lsl_w_imm3_pending_wrong_extra", "cycles", { 0xE7, 0x48 }, 2, case_lsl_w_imm3_pending_wrong_extra },
  { "nop", "selftest", { 0x4E, 0x71 }, 2, case_nop },
  { "moveq", "selftest", { 0x70, 0x05 }, 2, case_moveq },
  { "move_w_to_mem", "selftest", { 0x30, 0x80 }, 2, case_move_w_to_mem },
  { "add_w", "selftest", { 0xD0, 0x41 }, 2, case_add_w },
  { "bra_short", "selftest", { 0x60, 0x04 }, 2, case_bra_short },
  { "rts", "selftest", { 0x4E, 0x75 }, 2, case_rts },
  { "trap0", "selftest", { 0x4E, 0x40 }, 2, case_trap0 },
  { "wrong_add", "selftest", { 0xD0, 0x41 }, 2, case_wrong_add },
  { "move_w_from_mem", "access", { 0x30, 0x10 }, 2, case_move_w_from_mem },
  { "move_w_from_mem_twice", "access", { 0x30, 0x10 }, 2, case_move_w_from_mem_twice },
  { "move_l_to_mem", "access", { 0x20, 0x80 }, 2, case_move_l_to_mem },
  { "move_l_to_mem_low_first", "access", { 0x20, 0x80 }, 2, case_move_l_to_mem_low_first },
  { "clr_w_no_read", "access", { 0x42, 0x50 }, 2, case_clr_w_no_read },
  { "clr_w_with_read", "access", { 0x42, 0x50 }, 2, case_clr_w_with_read },
  { "move_b_odd_only_wrong", "odd", { 0x10, 0x10 }, 2, case_move_b_odd_only_wrong },
  { "move_w_d0_d1_forces_imask7", "imask", { 0x32, 0x00 }, 2, case_move_w_d0_d1_forces_imask7 },
  { "move_usp_to_a0", "selftest", { 0x4E, 0x68 }, 2, case_move_usp_to_a0 },
  { "move_a0_to_usp_wrong", "selftest", { 0x4E, 0x60 }, 2, case_move_a0_to_usp_wrong },
  { "jsr_vector_area", "selftest", { 0x4E, 0xB9, 0x8A, 0x00, 0xE2, 0xBE }, 6, case_jsr_vector_area },
  { "divu_by_zero_no_trap", "selftest", { 0x80, 0xFC, 0x00, 0x00 }, 4, case_divu_by_zero_no_trap },
};

const int difftest_case_count = (int)(sizeof(difftest_cases) / sizeof(difftest_cases[0]));
