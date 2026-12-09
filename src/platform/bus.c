#include "bus.h"

#include <stdio.h>

uint8_t rom[ROM_MAX];
uint32_t rom_size;
uint8_t ram[0x10000];

int bus_load_rom(const char *path)
{
  FILE *f = fopen(path, "rb");
  if (!f) return 0;
  rom_size = (uint32_t)fread(rom, 1, ROM_MAX, f);
  fclose(f);
  return 1;
}
