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
  uint16_t start, end;
};

/* z80.rs has the same two structures. */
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
  int64_t cycles, stop_at;
};

extern const struct z80_image z80_driver_image;

uint8_t z80_read8(struct z80 *z, uint16_t addr);
void z80_write8(struct z80 *z, uint16_t addr, uint8_t value);
_Noreturn void z80_untranslated(struct z80 *z);

static inline uint16_t z80_get_bc(const struct z80 *z) { return (uint16_t)((z->b << 8) | z->c); }

static inline uint16_t z80_get_de(const struct z80 *z) { return (uint16_t)((z->d << 8) | z->e); }

static inline uint16_t z80_get_hl(const struct z80 *z) { return (uint16_t)((z->h << 8) | z->l); }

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

static inline uint8_t z80_parity(uint8_t v)
{
  v ^= (uint8_t)(v >> 4);
  v ^= (uint8_t)(v >> 2);
  v ^= (uint8_t)(v >> 1);
  return (uint8_t)((~v & 1) ? Z80_PF : 0);
}

static inline uint8_t z80_szxy_p(uint8_t v) { return (uint8_t)(z80_szxy(v) | z80_parity(v)); }

static inline uint8_t z80_add8(struct z80 *z, uint8_t a, uint8_t b, unsigned carry)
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

static inline uint8_t z80_sub8(struct z80 *z, uint8_t a, uint8_t b, unsigned carry)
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
  uint8_t f = (uint8_t)((z80_szxy(r) & ~(Z80_XF | Z80_YF)) | (b & (Z80_XF | Z80_YF)) | Z80_NF);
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

static inline void z80_rrca(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a & 1);
  z->a = (uint8_t)((z->a >> 1) | (c << 7));
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) | (z->a & (Z80_XF | Z80_YF)) |
                   (c ? Z80_CF : 0));
}

static inline void z80_rla(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a >> 7);
  z->a = (uint8_t)((z->a << 1) | (z->f & Z80_CF));
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) | (z->a & (Z80_XF | Z80_YF)) |
                   (c ? Z80_CF : 0));
}

static inline void z80_rra(struct z80 *z)
{
  uint8_t c = (uint8_t)(z->a & 1);
  z->a = (uint8_t)((z->a >> 1) | ((z->f & Z80_CF) << 7));
  z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) | (z->a & (Z80_XF | Z80_YF)) |
                   (c ? Z80_CF : 0));
}

static inline uint8_t z80_rl(struct z80 *z, uint8_t v)
{
  uint8_t c = (uint8_t)(v >> 7);
  v = (uint8_t)((v << 1) | (z->f & Z80_CF));
  z->f = (uint8_t)(z80_szxy_p(v) | (c ? Z80_CF : 0));
  return v;
}

static inline void z80_bit(struct z80 *z, uint8_t v, unsigned bit, uint8_t xy)
{
  uint8_t masked = (uint8_t)(v & (1u << bit));
  uint8_t f = (uint8_t)((z->f & Z80_CF) | Z80_HF | (xy & (Z80_XF | Z80_YF)));
  if (!masked) f |= (uint8_t)(Z80_ZF | Z80_PF);
  if (bit == 7 && masked) f |= Z80_SF;
  z->f = f;
}

static inline uint16_t z80_add16(struct z80 *z, uint16_t a, uint16_t b)
{
  uint32_t sum = (uint32_t)a + b;
  uint16_t r = (uint16_t)sum;
  uint8_t f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) | ((r >> 8) & (Z80_XF | Z80_YF)));
  if (((a & 0x0FFF) + (b & 0x0FFF)) > 0x0FFF) f |= Z80_HF;
  if (sum > 0xFFFF) f |= Z80_CF;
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
  uint8_t f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_CF)) | z80_xy_bit1(sum));
  if (bc != 0) f |= Z80_PF;
  z->f = f;
}

#define Z80_CHECK(addr_)                 \
  do {                                   \
    z->pc = (addr_);                     \
    if (z->cycles >= z->stop_at) return; \
  } while (0)

#endif
