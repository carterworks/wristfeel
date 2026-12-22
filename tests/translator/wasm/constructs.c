/* The C constructs ristar-wasm-emit accepts beyond what the 68000 translator writes today
 * (switch, variadic calls, enums, designated initializers, pointers in data), as functions
 * the harness runs from random CPU states like translated ones. check_wasm_emit.py builds
 * this unit with emcc and with ristar-wasm-emit and compares the two. */
#include <stdint.h>

#include "m68k.h"
#include "z80.h"

void test_vlog(const char *format, ...);

enum { SMALL = 3, MEDIUM, LARGE = MEDIUM * 4 + 1, NEGATIVE = -7 };

struct table_desc {
  uint16_t first;
  uint8_t kind;
  const uint8_t *bytes;
  const struct z80_mutable_range *ranges;
  unsigned count;
  void (*handler)(struct cpu *c);
  const char *name;
};

static const uint8_t desc_bytes[6] = { 9, 8, 7, 6, 5, 4 };
static const struct z80_mutable_range desc_ranges[] = { { 1, 2 }, { 300, 65535u } };

void fn_000100(struct cpu *c);

static const struct table_desc desc = {
  .kind = SMALL,
  .bytes = desc_bytes,
  .ranges = desc_ranges,
  .count = 2,
  .handler = fn_000100,
  .name = "desc",
  .first = 0x1234,
};

static const struct table_desc *const descs[2] = { &desc, 0 };

void fn_000100(struct cpu *c)
{
  uint32_t total = 0;
  switch (c->d[0] & 15) {
  case 0:
    total += 1;
  case 1:
  case SMALL: {
    uint32_t shared = c->d[1] >> 3;
    total += shared;
    break;
  }
  default:
    total ^= 0x55;
  case 7:
    total += 7;
    if (c->d[2] & 1) break;
  case LARGE:
    total = total * 3 + LARGE;
  }
  c->d[3] = total;
}

void fn_000110(struct cpu *c)
{
  int32_t value = (int32_t)c->d[0] % 12;
  uint32_t i;
  for (i = 0; i < (c->d[1] & 7); i++) {
    switch (value) {
    case NEGATIVE:
      c->d[2] += 100;
      continue;
    case -1:
      value = 5;
      break;
    case 5:
      c->d[2] ^= i;
      switch ((uint8_t)c->d[3]) {
      case 0xFF:
        c->d[4] = 1;
        break;
      case 0x80:
        c->d[4] = 2;
      }
      break;
    case 11:
      goto done;
    }
    value--;
  }
done:
  c->d[5] = (uint32_t)value + i;
}

void fn_000120(struct cpu *c)
{
  uint64_t wide = ((uint64_t)c->d[0] << 32) | c->d[1];
  int64_t signed_wide = (int64_t)wide;
  switch (wide & 0x1F) {
  case 0x10:
    c->d[2] = 1;
    break;
  case 0x1F:
    c->d[2] = 2;
    break;
  default:
    c->d[2] = 3;
  }
  switch (signed_wide >> 60) {
  case -8:
    c->d[3] = 10;
    break;
  case 7:
    c->d[3] = 11;
    break;
  }
  switch (c->d[4]) {
  default:
    c->d[4] += 1;
  }
  switch (c->d[5]) {
  }
}

void fn_000130(struct cpu *c)
{
  uint8_t small = (uint8_t)c->d[0];
  unsigned long long big = ((unsigned long long)c->d[1] << 20) + c->d[2];
  if (c->d[3] & 1)
    test_vlog("%u %llu %d", small, big, (int8_t)c->d[4]);
  else
    test_vlog("%d %p", (int)c->d[4], &c->d[5]);
  test_vlog("%x", (uint16_t)c->d[6] + LARGE);
  if ((c->d[7] & 3) == 0)
    z80_trap((struct z80 *)c, "trap %u %llu", small, big);
  c->d[7] = small + 1u;
}

void fn_000140(struct cpu *c)
{
  const struct table_desc *d = descs[c->d[0] & 1];
  if (d == 0) {
    c->d[1] = 0;
    return;
  }
  c->d[1] = d->bytes[c->d[2] % 6] + d->first + d->kind;
  c->d[2] = d->ranges[c->d[3] & 1].end + d->count;
  c->d[3] = (uint8_t)d->name[c->d[4] & 3];
  c->d[4] = (d->handler != 0) + (d->ranges == desc_ranges);
}

const struct m68k_func m68k_functab[] = {
  { 0x000100u, fn_000100 },
  { 0x000110u, fn_000110 },
  { 0x000120u, fn_000120 },
  { 0x000130u, fn_000130 },
  { 0x000140u, fn_000140 },
};
const unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];
