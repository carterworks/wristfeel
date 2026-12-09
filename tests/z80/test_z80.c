#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "harness.h"
#include "z80.h"

uint16_t z80_test_out_port;
uint8_t z80_test_out_value;

static uint8_t ram[65536];

uint8_t z80_read8(struct z80 *z, uint16_t addr)
{
  (void)z;
  return ram[addr];
}

void z80_write8(struct z80 *z, uint16_t addr, uint8_t value)
{
  z80_code_write(z, addr);
  ram[addr] = value;
}

uint8_t z80_in(struct z80 *z, uint16_t port)
{
  (void)z;
  return (uint8_t)(port & 0xFF);
}

void z80_out(struct z80 *z, uint16_t port, uint8_t value)
{
  z80_test_out_port = port;
  z80_test_out_value = value;
  if ((port & 0xFF) == 0x7E)
    z->irq = 0;
}

uint8_t z80_int_ack(struct z80 *z)
{
  (void)z;
  return 0xFF;
}

static void begin(struct z80 *z, const struct z80_case *tc)
{
  memset(ram, 0, sizeof ram);
  z80_reset(z);
  z->image = NULL;
  z->image_ok = 1;
  z->run = tc->run;
  z80_test_out_port = 0;
  z80_test_out_value = 0;
  tc->setup(z, ram);
}

static int same_state(const struct z80 *a, const struct z80 *b)
{
  return a->a == b->a && a->f == b->f && a->b == b->b && a->c == b->c &&
         a->d == b->d && a->e == b->e && a->h == b->h && a->l == b->l &&
         a->a2 == b->a2 && a->f2 == b->f2 && a->b2 == b->b2 &&
         a->c2 == b->c2 && a->d2 == b->d2 && a->e2 == b->e2 &&
         a->h2 == b->h2 && a->l2 == b->l2 && a->ix == b->ix &&
         a->iy == b->iy && a->sp == b->sp && a->pc == b->pc &&
         a->wz == b->wz && a->i == b->i && a->r == b->r &&
         a->iff1 == b->iff1 &&
         a->iff2 == b->iff2 && a->im == b->im && a->halted == b->halted &&
         a->irq == b->irq && a->nmi == b->nmi && a->cycles == b->cycles;
}

static int run_all(void)
{
  unsigned failed = 0;
  for (unsigned i = 0; i < z80_case_count; i++) {
    const struct z80_case *tc = &z80_cases[i];
    struct z80 z;
    begin(&z, tc);
    z80_run(&z, tc->budget);
    const char *bad = tc->check(&z, ram);
    if (bad != NULL) {
      printf("FAIL %s %s\n", tc->name, bad);
      failed++;
    } else {
      printf("ok %s\n", tc->name);
    }
  }
  printf("cases=%u failed=%u\n", z80_case_count, failed);
  return failed == 0 ? 0 : 1;
}

static const struct z80_case *resume_case(void)
{
  for (unsigned i = 0; i < z80_case_count; i++) {
    if (z80_cases[i].resume)
      return &z80_cases[i];
  }
  return NULL;
}

static int run_resume(void)
{
  const struct z80_case *tc = resume_case();
  if (tc == NULL) {
    printf("FAIL resume no case is marked resume\n");
    return 1;
  }
  struct z80 reference;
  static uint8_t reference_ram[65536];
  begin(&reference, tc);
  z80_run(&reference, tc->budget);
  const char *bad = tc->check(&reference, ram);
  if (bad != NULL) {
    printf("FAIL resume reference %s\n", bad);
    return 1;
  }
  memcpy(reference_ram, ram, sizeof ram);

  int64_t boundaries[512];
  unsigned count = 0;
  struct z80 step;
  begin(&step, tc);
  while (step.cycles < tc->budget && count < 512) {
    z80_run(&step, 1);
    boundaries[count++] = step.cycles;
  }
  if (count < 2) {
    printf("FAIL resume boundaries=%u\n", count);
    return 1;
  }

  unsigned checked = 0;
  for (unsigned i = 0; i + 1 < count; i++) {
    struct z80 part;
    begin(&part, tc);
    z80_run(&part, boundaries[i]);
    if (part.cycles != boundaries[i]) {
      printf("FAIL resume split=%u cycles=%lld expected=%lld\n", i,
             (long long)part.cycles, (long long)boundaries[i]);
      return 1;
    }
    z80_run(&part, tc->budget - part.cycles);
    if (!same_state(&part, &reference)) {
      printf("FAIL resume split=%u state differs\n", i);
      return 1;
    }
    if (memcmp(ram, reference_ram, sizeof ram) != 0) {
      printf("FAIL resume split=%u memory differs\n", i);
      return 1;
    }
    checked++;
  }
  printf("ok resume boundaries=%u splits=%u\n", count, checked);
  return 0;
}

static void load_driver(struct z80 *z)
{
  memset(ram, 0, sizeof ram);
  memcpy(ram + z80_driver_image.base, z80_driver_image.bytes,
         z80_driver_image.size);
  z80_reset(z);
  z->image = &z80_driver_image;
  z80_image_loaded(z);
}

static int driver_waiting(const struct z80 *z)
{
  return z->pc == 0x0016 || z->pc == 0x0019 || z->pc == 0x001A;
}

static int run_guard(const char *mode)
{
  struct z80 z;
  load_driver(&z);
  if (strcmp(mode, "code") == 0) {
    z80_write8(&z, 0x0000, 0xFF);
    printf("FAIL guard-code did not trap\n");
    return 1;
  }
  if (strcmp(mode, "operand") == 0) {
    z80_write8(&z, 0x006E, 0x55);
    if (ram[0x006E] != 0x55) {
      printf("FAIL guard-operand not stored\n");
      return 1;
    }
    printf("ok guard-operand\n");
    return 0;
  }
  if (strcmp(mode, "data") == 0) {
    z80_write8(&z, 0x0300, 0x55);
    if (ram[0x0300] != 0x55) {
      printf("FAIL guard-data not stored\n");
      return 1;
    }
    printf("ok guard-data\n");
    return 0;
  }
  if (strcmp(mode, "mismatch") == 0) {
    ram[0x0100] ^= 0xFF;
    z80_image_loaded(&z);
    printf("FAIL guard-mismatch did not trap\n");
    return 1;
  }
  printf("FAIL guard unknown mode %s\n", mode);
  return 1;
}

static int run_driver(const char *mode)
{
  struct z80 z;
  load_driver(&z);
  z.pc = 0;
  z80_run(&z, 5000);
  if (!driver_waiting(&z)) {
    printf("FAIL driver-smoke pc=%04X after init\n", z.pc);
    return 1;
  }
  for (unsigned addr = 0x1FEA; addr <= 0x1FFF; addr++) {
    if (ram[addr] != 0) {
      printf("FAIL driver-smoke mailbox %04X=%02X\n", addr, ram[addr]);
      return 1;
    }
  }
  if (strcmp(mode, "smoke") == 0) {
    printf("ok driver-smoke cycles=%lld pc=%04X\n", (long long)z.cycles,
           z.pc);
    return 0;
  }
  ram[0x1FFE] = 0x80;
  z80_run(&z, 200000);
  if (!driver_waiting(&z)) {
    printf("FAIL driver-run pc=%04X after work loop\n", z.pc);
    return 1;
  }
  if (ram[0x4000] != 0x2B || ram[0x4001] != 0x00) {
    printf("FAIL driver-run ym latch %02X %02X\n", ram[0x4000],
           ram[0x4001]);
    return 1;
  }
  if (ram[0x1FFE] != 0 || ram[0x1FFF] != 0) {
    printf("FAIL driver-run mailbox %02X %02X\n", ram[0x1FFE],
           ram[0x1FFF]);
    return 1;
  }
  printf("ok driver-run cycles=%lld pc=%04X\n", (long long)z.cycles, z.pc);
  return 0;
}

int main(int argc, char **argv)
{
  if (argc == 1)
    return run_all();
  if (strcmp(argv[1], "--resume") == 0)
    return run_resume();
  if (strcmp(argv[1], "--guard-code") == 0 ||
      strcmp(argv[1], "--guard-operand") == 0 ||
      strcmp(argv[1], "--guard-data") == 0 ||
      strcmp(argv[1], "--guard-mismatch") == 0)
    return run_guard(argv[1] + 8);
  if (strcmp(argv[1], "--driver-smoke") == 0)
    return run_driver("smoke");
  if (strcmp(argv[1], "--driver-run") == 0)
    return run_driver("run");
  printf("FAIL unknown option %s\n", argv[1]);
  return 1;
}
