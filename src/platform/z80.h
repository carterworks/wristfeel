#ifndef Z80_H
#define Z80_H

#include <stdint.h>

struct z80;

enum {
  Z80_CF = 0x01,
  Z80_NF = 0x02,
  Z80_PF = 0x04,
  Z80_VF = 0x04,
  Z80_XF = 0x08,
  Z80_HF = 0x10,
  Z80_YF = 0x20,
  Z80_ZF = 0x40,
  Z80_SF = 0x80
};

struct z80_mutable_range {
  uint16_t start;
  uint16_t end;
};

struct z80_image {
  uint16_t base;
  uint16_t size;
  uint16_t code_end;
  const uint8_t *bytes;
  const struct z80_mutable_range *mutable_ranges;
  unsigned mutable_count;
  void (*run)(struct z80 *);
};

struct z80 {
  uint8_t a, f, b, c, d, e, h, l;
  uint8_t a2, f2, b2, c2, d2, e2, h2, l2;
  uint16_t ix, iy, sp, pc;
  uint16_t wz;
  uint8_t i, r;
  uint8_t iff1, iff2, im, halted, ei_delay;
  uint8_t irq, nmi;
  int64_t cycles, budget_end;
  const struct z80_image *image;
  uint8_t image_ok;
  void (*run)(struct z80 *);
};

extern struct z80 g_z80;

extern const struct z80_image z80_driver_image;
void z80_driver_run(struct z80 *z);

uint8_t z80_read8(struct z80 *z, uint16_t addr);
void z80_write8(struct z80 *z, uint16_t addr, uint8_t value);
uint8_t z80_in(struct z80 *z, uint16_t port);
void z80_out(struct z80 *z, uint16_t port, uint8_t value);
uint8_t z80_int_ack(struct z80 *z);

void z80_reset(struct z80 *z);
void z80_image_loaded(struct z80 *z);
void z80_code_write(struct z80 *z, uint16_t addr);
void z80_run(struct z80 *z, int64_t tstates);
void z80_irq(struct z80 *z, int asserted);
void z80_nmi(struct z80 *z);
_Noreturn void z80_trap(struct z80 *z, const char *fmt, ...);

static inline uint16_t z80_get_bc(const struct z80 *z)
{
  return (uint16_t)((z->b << 8) | z->c);
}

static inline uint16_t z80_get_de(const struct z80 *z)
{
  return (uint16_t)((z->d << 8) | z->e);
}

static inline uint16_t z80_get_hl(const struct z80 *z)
{
  return (uint16_t)((z->h << 8) | z->l);
}

static inline uint16_t z80_get_af(const struct z80 *z)
{
  return (uint16_t)((z->a << 8) | z->f);
}

static inline void z80_set_bc(struct z80 *z, uint16_t v)
{
  z->b = (uint8_t)(v >> 8);
  z->c = (uint8_t)v;
}

static inline void z80_set_de(struct z80 *z, uint16_t v)
{
  z->d = (uint8_t)(v >> 8);
  z->e = (uint8_t)v;
}

static inline void z80_set_hl(struct z80 *z, uint16_t v)
{
  z->h = (uint8_t)(v >> 8);
  z->l = (uint8_t)v;
}

static inline void z80_set_af(struct z80 *z, uint16_t v)
{
  z->a = (uint8_t)(v >> 8);
  z->f = (uint8_t)v;
}

static inline uint16_t z80_read16(struct z80 *z, uint16_t addr)
{
  uint8_t lo = z80_read8(z, addr);
  uint8_t hi = z80_read8(z, (uint16_t)(addr + 1));
  return (uint16_t)(lo | (hi << 8));
}

static inline void z80_write16(struct z80 *z, uint16_t addr, uint16_t v)
{
  z80_write8(z, addr, (uint8_t)v);
  z80_write8(z, (uint16_t)(addr + 1), (uint8_t)(v >> 8));
}

static inline void z80_push16(struct z80 *z, uint16_t v)
{
  z->sp--;
  z80_write8(z, z->sp, (uint8_t)(v >> 8));
  z->sp--;
  z80_write8(z, z->sp, (uint8_t)v);
}

static inline uint16_t z80_pop16(struct z80 *z)
{
  uint8_t lo = z80_read8(z, z->sp);
  z->sp++;
  uint8_t hi = z80_read8(z, z->sp);
  z->sp++;
  return (uint16_t)(lo | (hi << 8));
}

static inline uint8_t z80_szxy(uint8_t v)
{
  return (uint8_t)((v & (Z80_SF | Z80_YF | Z80_XF)) | (v == 0 ? Z80_ZF : 0));
}

static inline void z80_inc_r(struct z80 *z, unsigned count)
{
  z->r = (uint8_t)((z->r & 0x80) | ((z->r + count) & 0x7F));
}

static inline uint8_t z80_parity(uint8_t v)
{
  v ^= (uint8_t)(v >> 4);
  v ^= (uint8_t)(v >> 2);
  v ^= (uint8_t)(v >> 1);
  return (uint8_t)((~v & 1) ? Z80_PF : 0);
}

static inline uint8_t z80_szxy_p(uint8_t v)
{
  return (uint8_t)(z80_szxy(v) | z80_parity(v));
}

static inline uint8_t z80_add8(struct z80 *z, uint8_t a, uint8_t b,
                               unsigned carry)
{
  unsigned sum = (unsigned)a + b + carry;
  uint8_t r = (uint8_t)sum;
  uint8_t f = z80_szxy(r);
  if (((a & 0x0F) + (b & 0x0F) + carry) > 0x0F) f |= Z80_HF;
  if ((~((unsigned)a ^ b) & ((unsigned)a ^ r) & 0x80) != 0) f |= Z80_VF;
  if (sum > 0xFF) f |= Z80_CF;
  z->f = f;
  return r;
}

static inline uint8_t z80_sub8(struct z80 *z, uint8_t a, uint8_t b,
                               unsigned carry)
{
  unsigned diff = (unsigned)a - b - carry;
  uint8_t r = (uint8_t)diff;
  uint8_t f = (uint8_t)(z80_szxy(r) | Z80_NF);
  if ((((unsigned)(a & 0x0F) - (b & 0x0F) - carry) & 0x10) != 0) f |= Z80_HF;
  if ((((unsigned)a ^ b) & ((unsigned)a ^ r) & 0x80) != 0) f |= Z80_VF;
  if ((diff & 0x100) != 0) f |= Z80_CF;
  z->f = f;
  return r;
}

static inline void z80_cp8(struct z80 *z, uint8_t a, uint8_t b)
{
  unsigned diff = (unsigned)a - b;
  uint8_t r = (uint8_t)diff;
  uint8_t f = (uint8_t)((z80_szxy(r) & ~(Z80_XF | Z80_YF)) |
                        (b & (Z80_XF | Z80_YF)) | Z80_NF);
  if ((((unsigned)(a & 0x0F) - (b & 0x0F)) & 0x10) != 0) f |= Z80_HF;
  if ((((unsigned)a ^ b) & ((unsigned)a ^ r) & 0x80) != 0) f |= Z80_VF;
  if ((diff & 0x100) != 0) f |= Z80_CF;
  z->f = f;
}

static inline uint8_t z80_and8(struct z80 *z, uint8_t a, uint8_t b)
{
  uint8_t r = (uint8_t)(a & b);
  z->f = (uint8_t)(z80_szxy_p(r) | Z80_HF);
  return r;
}

static inline uint8_t z80_or8(struct z80 *z, uint8_t a, uint8_t b)
{
  uint8_t r = (uint8_t)(a | b);
  z->f = z80_szxy_p(r);
  return r;
}

static inline uint8_t z80_xor8(struct z80 *z, uint8_t a, uint8_t b)
{
  uint8_t r = (uint8_t)(a ^ b);
  z->f = z80_szxy_p(r);
  return r;
}

static inline uint8_t z80_inc8(struct z80 *z, uint8_t v)
{
  uint8_t r = (uint8_t)(v + 1);
  uint8_t f = (uint8_t)((z->f & Z80_CF) | z80_szxy(r));
  if ((v & 0x0F) == 0x0F) f |= Z80_HF;
  if (v == 0x7F) f |= Z80_VF;
  z->f = f;
  return r;
}

static inline uint8_t z80_dec8(struct z80 *z, uint8_t v)
{
  uint8_t r = (uint8_t)(v - 1);
  uint8_t f = (uint8_t)((z->f & Z80_CF) | z80_szxy(r) | Z80_NF);
  if ((v & 0x0F) == 0) f |= Z80_HF;
  if (v == 0x80) f |= Z80_VF;
  z->f = f;
  return r;
}

static inline uint8_t z80_neg8(struct z80 *z, uint8_t v)
{
  return z80_sub8(z, 0, v, 0);
}

static inline void z80_daa(struct z80 *z)
{
  uint8_t before = z->a;
  uint8_t correction = 0;
  uint8_t carry = (uint8_t)(z->f & Z80_CF);
  if ((z->f & Z80_HF) || (z->a & 0x0F) > 9) correction |= 0x06;
  if (carry || z->a > 0x99) {
    correction |= 0x60;
    carry = Z80_CF;
  }
  if (z->f & Z80_NF) z->a = (uint8_t)(z->a - correction);
  else z->a = (uint8_t)(z->a + correction);
  z->f = (uint8_t)((z->f & Z80_NF) | carry | z80_szxy_p(z->a));
  if (((before ^ z->a ^ correction) & 0x10) != 0) z->f |= Z80_HF;
}

static inline void z80_rlca(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a >> 7);
  z->a = (uint8_t)((z->a << 1) | c);
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) |
                   (z->a & (Z80_XF | Z80_YF)) | (c ? Z80_CF : 0));
}

static inline void z80_rrca(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a & 1);
  z->a = (uint8_t)((z->a >> 1) | (c << 7));
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) |
                   (z->a & (Z80_XF | Z80_YF)) | (c ? Z80_CF : 0));
}

static inline void z80_rla(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a >> 7);
  z->a = (uint8_t)((z->a << 1) | (z->f & Z80_CF));
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) |
                   (z->a & (Z80_XF | Z80_YF)) | (c ? Z80_CF : 0));
}

static inline void z80_rra(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a & 1);
  z->a = (uint8_t)((z->a >> 1) | ((z->f & Z80_CF) << 7));
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) |
                   (z->a & (Z80_XF | Z80_YF)) | (c ? Z80_CF : 0));
}

static inline uint8_t z80_rlc(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v >> 7);
  v = (uint8_t)((v << 1) | c);
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline uint8_t z80_rrc(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v & 1);
  v = (uint8_t)((v >> 1) | (c << 7));
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline uint8_t z80_rl(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v >> 7);
  v = (uint8_t)((v << 1) | (z->f & Z80_CF));
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline uint8_t z80_rr(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v & 1);
  v = (uint8_t)((v >> 1) | ((z->f & Z80_CF) << 7));
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline uint8_t z80_sla(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v >> 7);
  v = (uint8_t)(v << 1);
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline uint8_t z80_sra(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v & 1);
  v = (uint8_t)((v >> 1) | (v & 0x80));
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline uint8_t z80_srl(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v & 1);
  v = (uint8_t)(v >> 1);
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline void z80_bit(struct z80 *z, uint8_t v, unsigned bit, uint8_t xy)
{
  uint8_t masked = (uint8_t)(v & (1u << bit));
  uint8_t f = (uint8_t)((z->f & Z80_CF) | Z80_HF |
                        (xy & (Z80_XF | Z80_YF)));
  if (!masked) f |= (uint8_t)(Z80_ZF | Z80_PF);
  if (bit == 7 && masked) f |= Z80_SF;
  z->f = f;
}

static inline uint16_t z80_add16(struct z80 *z, uint16_t a, uint16_t b)
{
  uint32_t sum = (uint32_t)a + b;
  uint16_t r = (uint16_t)sum;
  uint8_t f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) |
                        ((r >> 8) & (Z80_XF | Z80_YF)));
  if (((a & 0x0FFF) + (b & 0x0FFF)) > 0x0FFF) f |= Z80_HF;
  if (sum > 0xFFFF) f |= Z80_CF;
  z->f = f;
  return r;
}

static inline uint16_t z80_adc16(struct z80 *z, uint16_t a, uint16_t b)
{
  unsigned carry = z->f & Z80_CF;
  uint32_t sum = (uint32_t)a + b + carry;
  uint16_t r = (uint16_t)sum;
  uint8_t f = (uint8_t)(((uint8_t)(r >> 8) & (Z80_SF | Z80_XF | Z80_YF)) |
                        (r == 0 ? Z80_ZF : 0));
  if (((a & 0x0FFF) + (b & 0x0FFF) + carry) > 0x0FFF) f |= Z80_HF;
  if ((~((unsigned)a ^ b) & ((unsigned)a ^ r) & 0x8000) != 0) f |= Z80_VF;
  if (sum > 0xFFFF) f |= Z80_CF;
  z->f = f;
  return r;
}

static inline uint16_t z80_sbc16(struct z80 *z, uint16_t a, uint16_t b)
{
  unsigned carry = z->f & Z80_CF;
  uint32_t diff = (uint32_t)a - b - carry;
  uint16_t r = (uint16_t)diff;
  uint8_t f = (uint8_t)(((uint8_t)(r >> 8) & (Z80_SF | Z80_XF | Z80_YF)) |
                        (r == 0 ? Z80_ZF : 0) | Z80_NF);
  if ((((unsigned)(a & 0x0FFF) - (b & 0x0FFF) - carry) & 0x1000) != 0)
    f |= Z80_HF;
  if ((((unsigned)a ^ b) & ((unsigned)a ^ r) & 0x8000) != 0) f |= Z80_VF;
  if ((diff & 0x10000) != 0) f |= Z80_CF;
  z->f = f;
  return r;
}

static inline uint8_t z80_xy_bit1(uint8_t v)
{
  return (uint8_t)((v & Z80_XF) | ((v & 0x02) ? Z80_YF : 0));
}

static inline void z80_ldi_flags(struct z80 *z, uint8_t value, uint16_t bc)
{
  uint8_t sum = (uint8_t)(z->a + value);
  uint8_t f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_CF)) |
                        z80_xy_bit1(sum));
  if (bc != 0) f |= Z80_PF;
  z->f = f;
}

static inline void z80_cpi_flags(struct z80 *z, uint8_t value, uint16_t bc)
{
  uint8_t r = (uint8_t)(z->a - value);
  uint8_t h = (uint8_t)(((z->a & 0x0F) < (value & 0x0F)) ? Z80_HF : 0);
  uint8_t adjusted = (uint8_t)(z->a - value - (h ? 1 : 0));
  uint8_t f = (uint8_t)((z->f & Z80_CF) | (r & Z80_SF) |
                        (r == 0 ? Z80_ZF : 0) | h | Z80_NF |
                        z80_xy_bit1(adjusted));
  if (bc != 0) f |= Z80_PF;
  z->f = f;
}

static inline void z80_io_flags(struct z80 *z, uint8_t value, uint8_t b,
                                uint8_t addend)
{
  unsigned k = (unsigned)value + addend;
  uint8_t f = (uint8_t)((b & Z80_SF) | (b == 0 ? Z80_ZF : 0) |
                        ((value & 0x80) ? Z80_NF : 0) |
                        (b & (Z80_XF | Z80_YF)));
  if (k > 0xFF) f |= (uint8_t)(Z80_HF | Z80_CF);
  f |= z80_parity((uint8_t)((k & 7) ^ b));
  z->f = f;
}

static inline uint8_t z80_in8(struct z80 *z, uint8_t value)
{
  z->f = (uint8_t)((z->f & Z80_CF) | z80_szxy_p(value));
  return value;
}

static inline void z80_rrd(struct z80 *z, uint16_t addr)
{
  uint8_t m = z80_read8(z, addr);
  z80_write8(z, addr, (uint8_t)(((m >> 4) & 0x0F) | ((z->a & 0x0F) << 4)));
  z->a = (uint8_t)((z->a & 0xF0) | (m & 0x0F));
  z->f = (uint8_t)((z->f & Z80_CF) | z80_szxy_p(z->a));
}

static inline void z80_rld(struct z80 *z, uint16_t addr)
{
  uint8_t m = z80_read8(z, addr);
  z80_write8(z, addr, (uint8_t)(((m << 4) & 0xF0) | (z->a & 0x0F)));
  z->a = (uint8_t)((z->a & 0xF0) | ((m >> 4) & 0x0F));
  z->f = (uint8_t)((z->f & Z80_CF) | z80_szxy_p(z->a));
}

static inline int z80_irq_due(const struct z80 *z)
{
  return z->irq && z->iff1 && !z->ei_delay;
}

static inline int z80_boundary(struct z80 *z, uint16_t pc)
{
  z->pc = pc;
  if (z->cycles >= z->budget_end) return 1;
  if (z->ei_delay) {
    z->ei_delay = 0;
    return z->nmi;
  }
  return z80_irq_due(z) || z->nmi;
}

#define Z80_CHECK(addr_) do { if (z80_boundary(z, (addr_))) return; } while (0)

#endif
