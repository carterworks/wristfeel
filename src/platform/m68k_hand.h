#ifndef M68K_HAND_H
#define M68K_HAND_H

#include <stdint.h>

#include "bus.h"
#include "m68k.h"

static inline void m68k_charge(struct cpu *c, int64_t master_clocks)
{
  c->pending += master_clocks;
}

static inline int m68k_sync_point(struct cpu *c, uint32_t pc)
{
  c->cycles += c->pending;
  c->pending = 0;
  if (c->cycles >= c->cycle_end && m68k_sync(c, pc)) return 1;
  c->insn_pc = pc;
  M68K_TRACE_HOOK(c, pc);
  c->pending = 0;
  return 0;
}

#define SYNC(pc_) do { if (m68k_sync_point(c, (uint32_t)(pc_))) return; } while (0)
#define CHARGE(master_clocks_) m68k_charge(c, (int64_t)(master_clocks_))

static inline uint32_t m68k_hand_size_mask(unsigned bits)
{
  return bits == 32 ? 0xFFFFFFFFu : ((1u << bits) - 1u);
}

static inline void m68k_hand_set_nz(struct cpu *c, uint32_t value, unsigned bits)
{
  c->n = (uint8_t)((value >> (bits - 1)) & 1u);
  c->z = (uint8_t)((value & m68k_hand_size_mask(bits)) == 0);
}

static inline void m68k_hand_clear_vc(struct cpu *c)
{
  c->v = 0;
  c->c = 0;
}

static inline void m68k_flags_move(struct cpu *c, uint32_t value, unsigned bits)
{
  m68k_hand_set_nz(c, value, bits);
  m68k_hand_clear_vc(c);
}

static inline void m68k_flags_logic(struct cpu *c, uint32_t value, unsigned bits)
{
  m68k_hand_set_nz(c, value, bits);
  m68k_hand_clear_vc(c);
}

static inline void m68k_flags_add(struct cpu *c, uint32_t src, uint32_t dst,
                                   uint32_t result, unsigned bits)
{
  uint32_t mask = m68k_hand_size_mask(bits);
  src &= mask;
  dst &= mask;
  result &= mask;
  c->x = c->c = (uint8_t)(((uint64_t)src + (uint64_t)dst) > mask);
  c->v = (uint8_t)((((src ^ result) & (dst ^ result)) >> (bits - 1)) & 1u);
  m68k_hand_set_nz(c, result, bits);
}

static inline void m68k_flags_sub(struct cpu *c, uint32_t src, uint32_t dst,
                                   uint32_t result, unsigned bits)
{
  uint32_t mask = m68k_hand_size_mask(bits);
  src &= mask;
  dst &= mask;
  result &= mask;
  c->x = c->c = (uint8_t)((uint64_t)dst < (uint64_t)src);
  c->v = (uint8_t)((((src ^ dst) & (result ^ dst)) >> (bits - 1)) & 1u);
  m68k_hand_set_nz(c, result, bits);
}

static inline void m68k_flags_cmp(struct cpu *c, uint32_t src, uint32_t dst,
                                   uint32_t result, unsigned bits)
{
  uint32_t mask = m68k_hand_size_mask(bits);
  src &= mask;
  dst &= mask;
  result &= mask;
  c->c = (uint8_t)((uint64_t)dst < (uint64_t)src);
  c->v = (uint8_t)((((src ^ dst) & (result ^ dst)) >> (bits - 1)) & 1u);
  m68k_hand_set_nz(c, result, bits);
}

static inline void m68k_flags_move8(struct cpu *c, uint32_t value)
{
  m68k_flags_move(c, value, 8);
}

static inline void m68k_flags_move16(struct cpu *c, uint32_t value)
{
  m68k_flags_move(c, value, 16);
}

static inline void m68k_flags_move32(struct cpu *c, uint32_t value)
{
  m68k_flags_move(c, value, 32);
}

static inline void m68k_flags_logic8(struct cpu *c, uint32_t value)
{
  m68k_flags_logic(c, value, 8);
}

static inline void m68k_flags_logic16(struct cpu *c, uint32_t value)
{
  m68k_flags_logic(c, value, 16);
}

static inline void m68k_flags_logic32(struct cpu *c, uint32_t value)
{
  m68k_flags_logic(c, value, 32);
}

static inline void m68k_flags_add8(struct cpu *c, uint32_t src, uint32_t dst,
                                    uint32_t result)
{
  m68k_flags_add(c, src, dst, result, 8);
}

static inline void m68k_flags_add16(struct cpu *c, uint32_t src, uint32_t dst,
                                     uint32_t result)
{
  m68k_flags_add(c, src, dst, result, 16);
}

static inline void m68k_flags_add32(struct cpu *c, uint32_t src, uint32_t dst,
                                     uint32_t result)
{
  m68k_flags_add(c, src, dst, result, 32);
}

static inline void m68k_flags_sub8(struct cpu *c, uint32_t src, uint32_t dst,
                                    uint32_t result)
{
  m68k_flags_sub(c, src, dst, result, 8);
}

static inline void m68k_flags_sub16(struct cpu *c, uint32_t src, uint32_t dst,
                                     uint32_t result)
{
  m68k_flags_sub(c, src, dst, result, 16);
}

static inline void m68k_flags_sub32(struct cpu *c, uint32_t src, uint32_t dst,
                                     uint32_t result)
{
  m68k_flags_sub(c, src, dst, result, 32);
}

static inline void m68k_flags_cmp8(struct cpu *c, uint32_t src, uint32_t dst,
                                    uint32_t result)
{
  m68k_flags_cmp(c, src, dst, result, 8);
}

static inline void m68k_flags_cmp16(struct cpu *c, uint32_t src, uint32_t dst,
                                     uint32_t result)
{
  m68k_flags_cmp(c, src, dst, result, 16);
}

static inline void m68k_flags_cmp32(struct cpu *c, uint32_t src, uint32_t dst,
                                     uint32_t result)
{
  m68k_flags_cmp(c, src, dst, result, 32);
}

static inline int m68k_cc_t(const struct cpu *c)
{
  (void)c;
  return 1;
}

static inline int m68k_cc_f(const struct cpu *c)
{
  (void)c;
  return 0;
}

static inline int m68k_cc_hi(const struct cpu *c)
{
  return !c->c && !c->z;
}

static inline int m68k_cc_ls(const struct cpu *c)
{
  return c->c || c->z;
}

static inline int m68k_cc_cc(const struct cpu *c)
{
  return !c->c;
}

static inline int m68k_cc_cs(const struct cpu *c)
{
  return c->c;
}

static inline int m68k_cc_ne(const struct cpu *c)
{
  return !c->z;
}

static inline int m68k_cc_eq(const struct cpu *c)
{
  return c->z;
}

static inline int m68k_cc_vc(const struct cpu *c)
{
  return !c->v;
}

static inline int m68k_cc_vs(const struct cpu *c)
{
  return c->v;
}

static inline int m68k_cc_pl(const struct cpu *c)
{
  return !c->n;
}

static inline int m68k_cc_mi(const struct cpu *c)
{
  return c->n;
}

static inline int m68k_cc_ge(const struct cpu *c)
{
  return !(c->n ^ c->v);
}

static inline int m68k_cc_lt(const struct cpu *c)
{
  return c->n ^ c->v;
}

static inline int m68k_cc_gt(const struct cpu *c)
{
  return !c->z && !(c->n ^ c->v);
}

static inline int m68k_cc_le(const struct cpu *c)
{
  return c->z || (c->n ^ c->v);
}

/* MULU's extra clocks are two per set bit of the source word; the translator
   spells the same count as an inline popcount. */
static inline unsigned m68k_mulu_extra_cycles(uint16_t source)
{
  return 2u * (unsigned)__builtin_popcount(source);
}

/* DIVU/DIVS by zero: the translated instruction stops the program here with
   this report, so a replacement stops it with the same one. The trap report
   names c->insn_pc as the site, which INSN() has set to the divide in the
   translation but is the last sync point in a hand-written body. */
static inline _Noreturn void m68k_divide_by_zero(struct cpu *c, uint32_t pc)
{
  c->insn_pc = pc;
  m68k_trap(c, pc, "division by zero");
}

static inline void m68k_rts(struct cpu *c)
{
  uint32_t return_address = rd32(c->a[7]);
  c->a[7] += 4;
  c->pc = return_address;
}

static inline int m68k_call(struct cpu *c, m68k_fn *target, uint32_t ret)
{
  c->a[7] -= 4;
  wr32(c->a[7], ret);
  uint32_t return_slot = c->a[7];
  target(c);
#ifdef M68K_TRACE
  if ((c->pc & 0xFFFFFFu) != (ret & 0xFFFFFFu))
    m68k_stack_abandon(c, return_slot);
#endif
  while ((c->pc & 0xFFFFFFu) != (ret & 0xFFFFFFu)) {
    if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return 0;
  }
  return 1;
}

static inline int m68k_call_indirect(struct cpu *c, uint32_t target,
                                     uint32_t jsr_pc, uint32_t ret)
{
  c->a[7] -= 4;
  wr32(c->a[7], ret);
  uint32_t return_slot = c->a[7];
  c->pc = target & 0xFFFFFFu;
  c->jump_from = jsr_pc;
  c->jump_kind = 'c';
  m68k_jump(c);
#ifdef M68K_TRACE
  if ((c->pc & 0xFFFFFFu) != (ret & 0xFFFFFFu))
    m68k_stack_abandon(c, return_slot);
#endif
  while ((c->pc & 0xFFFFFFu) != (ret & 0xFFFFFFu)) {
    if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return 0;
  }
  return 1;
}

#define m68k_jump_to(cpu_, target_, jmp_pc_) do { \
  (cpu_)->pc = (target_) & 0xFFFFFFu; \
  (cpu_)->jump_from = (jmp_pc_); \
  (cpu_)->jump_kind = 'j'; \
  __attribute__((musttail)) return m68k_jump((cpu_)); \
} while (0)

#endif
