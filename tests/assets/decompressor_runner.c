#include "gen.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct cpu g_cpu;
uint8_t rom[ROM_MAX];
uint32_t rom_size;
uint8_t ram[0x10000];

int m68k_sync(struct cpu *c, uint32_t pc) { (void)c; (void)pc; return 0; }
uint8_t io_read8(uint32_t addr) { (void)addr; return 0xFF; }
uint16_t io_read16(uint32_t addr) { (void)addr; return 0xFFFF; }
void io_write8(uint32_t addr, uint8_t value) { (void)addr; (void)value; }
void io_write16(uint32_t addr, uint16_t value) { (void)addr; (void)value; }

static int run_job(uint32_t function, uint32_t source, uint32_t dest,
                   uint32_t length, const char *path)
{
  memset(&g_cpu, 0, sizeof g_cpu);
  memset(ram, 0, sizeof ram);
  g_cpu.cycle_end = INT64_MAX;
  g_cpu.a[0] = source;
  g_cpu.a[1] = 0xFFFF0000u | (dest & 0xFFFFu);
  g_cpu.a[7] = 0xFFFFFE00u;
  if (function == 0x0049CC) {
    fn_0049CC(&g_cpu);
    length = 0x10000;
  } else if (function == 0x004BBE) {
    fn_004BBE(&g_cpu);
  } else {
    fprintf(stderr, "unknown function %06X\n", function);
    return 1;
  }
  FILE *file = fopen(path, "wb");
  if (!file) {
    fprintf(stderr, "cannot write %s\n", path);
    return 1;
  }
  uint32_t offset = function == 0x0049CC ? 0 : dest & 0xFFFFu;
  for (uint32_t index = 0; index < length; index++)
    if (fputc(ram[(offset + index) & 0xFFFFu], file) == EOF) return 1;
  return fclose(file) == 0 ? 0 : 1;
}

int main(int argc, char **argv)
{
  if (argc != 3) {
    fprintf(stderr, "usage: %s ROM JOBFILE\n", argv[0]);
    return 2;
  }
  FILE *rom_file = fopen(argv[1], "rb");
  if (!rom_file) {
    fprintf(stderr, "cannot read %s\n", argv[1]);
    return 2;
  }
  rom_size = (uint32_t)fread(rom, 1, sizeof rom, rom_file);
  fclose(rom_file);

  FILE *jobs = fopen(argv[2], "r");
  if (!jobs) {
    fprintf(stderr, "cannot read %s\n", argv[2]);
    return 2;
  }
  char path[1024];
  unsigned function, source, dest, length;
  unsigned count = 0;
  while (fscanf(jobs, "%x %x %x %u %1023s", &function, &source, &dest,
                &length, path) == 5) {
    if (run_job(function, source, dest, length, path) != 0) {
      fclose(jobs);
      return 1;
    }
    count++;
  }
  fclose(jobs);
  printf("jobs=%u\n", count);
  return 0;
}
