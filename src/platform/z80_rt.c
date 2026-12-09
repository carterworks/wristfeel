#include "z80.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

struct z80 g_z80;

static void z80_take_irq(struct z80 *z)
{
  if (z->im == 0)
    z80_trap(z, "interrupt mode 0 needs an opcode from the data bus");
  z80_push16(z, z->pc);
  z->halted = 0;
  z->iff1 = 0;
  z->iff2 = 0;
  z->ei_delay = 0;
  z->cycles += 13;
  if (z->im == 1) {
    z->wz = 0x0038;
    z->pc = 0x0038;
  } else {
    uint16_t vector = (uint16_t)((z->i << 8) | z80_int_ack(z));
    z->wz = vector;
    z->pc = vector;
  }
}

static void z80_take_nmi(struct z80 *z)
{
  z80_push16(z, z->pc);
  z->halted = 0;
  z->iff2 = z->iff1;
  z->iff1 = 0;
  z->ei_delay = 0;
  z->cycles += 11;
  z->wz = 0x0066;
  z->pc = 0x0066;
  z->nmi = 0;
}

void z80_reset(struct z80 *z)
{
  *z = (struct z80){0};
  z->a = 0xFF;
  z->f = 0xFF;
  z->b = 0xFF;
  z->c = 0xFF;
  z->d = 0xFF;
  z->e = 0xFF;
  z->h = 0xFF;
  z->l = 0xFF;
  z->ix = 0xFFFF;
  z->iy = 0xFFFF;
  z->sp = 0xFFFF;
  z->pc = 0x0000;
}

void z80_image_loaded(struct z80 *z)
{
  const struct z80_image *image = z->image;
  if (image == NULL)
    z80_trap(z, "image loaded without a descriptor");
  for (unsigned i = 0; i < image->size; i++) {
    uint16_t addr = (uint16_t)(image->base + i);
    uint8_t got = z80_read8(z, addr);
    if (got != image->bytes[i])
      z80_trap(z, "image mismatch at %04X: got %02X want %02X", addr, got,
               image->bytes[i]);
  }
  z->run = image->run;
  z->image_ok = 1;
}

void z80_code_write(struct z80 *z, uint16_t addr)
{
  const struct z80_image *image = z->image;
  if (image == NULL || !z->image_ok)
    return;
  if (addr < image->base || addr >= (uint16_t)(image->base + image->size))
    return;
  if ((uint16_t)(addr - image->base) >= image->code_end)
    return;
  for (unsigned i = 0; i < image->mutable_count; i++) {
    if (addr >= image->mutable_ranges[i].start &&
        addr < image->mutable_ranges[i].end)
      return;
  }
  z80_trap(z, "write into translated code at %04X", addr);
}

void z80_run(struct z80 *z, int64_t tstates)
{
  if (!z->image_ok || z->run == NULL)
    z80_trap(z, "run before the image was verified");
  z->budget_end = z->cycles + tstates;
  for (;;) {
    if (z->nmi) {
      z80_take_nmi(z);
      continue;
    }
    if (z80_irq_due(z)) {
      z80_take_irq(z);
      continue;
    }
    if (z->halted) {
      while (z->cycles < z->budget_end)
        z->cycles += 4;
      return;
    }
    if (z->cycles >= z->budget_end)
      return;
    z->run(z);
  }
}

void z80_irq(struct z80 *z, int asserted)
{
  z->irq = (uint8_t)(asserted != 0);
}

void z80_nmi(struct z80 *z)
{
  z->nmi = 1;
}

_Noreturn void z80_trap(struct z80 *z, const char *fmt, ...)
{
  va_list args;
  fprintf(stderr, "TRAP z80 pc=%04X: ", z->pc);
  va_start(args, fmt);
  vfprintf(stderr, fmt, args);
  va_end(args);
  fputc('\n', stderr);
  exit(3);
}
