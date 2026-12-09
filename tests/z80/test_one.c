#include <stdio.h>
#include <string.h>

#include "z80.h"

void z80_one_example(struct z80 *z);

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
  (void)z;
  (void)port;
  (void)value;
}

uint8_t z80_int_ack(struct z80 *z)
{
  (void)z;
  return 0xFF;
}

int main(void)
{
  struct z80 z;
  memset(ram, 0, sizeof ram);
  z80_reset(&z);
  z.image_ok = 1;
  z.pc = 0x1000;
  z.h = 0x80;
  z.l = 0x00;
  z80_one_example(&z);
  if (ram[0x8000] != 0x12) {
    printf("FAIL one-example memory=%02X\n", ram[0x8000]);
    return 1;
  }
  if (z.pc != 0x1002) {
    printf("FAIL one-example pc=%04X\n", z.pc);
    return 1;
  }
  if (z.cycles != 10) {
    printf("FAIL one-example cycles=%lld\n", (long long)z.cycles);
    return 1;
  }
  printf("ok one-example\n");
  return 0;
}
