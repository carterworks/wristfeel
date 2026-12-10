#include "gen.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct cpu g_cpu;
uint8_t rom[ROM_MAX];
uint32_t rom_size;
uint8_t ram[0x10000];

static uint8_t vdp_bytes[0x8000];
static uint32_t vdp_byte_count;

int m68k_sync(struct cpu *c, uint32_t pc) { (void)c; (void)pc; return 0; }
uint8_t io_read8(uint32_t addr) { (void)addr; return 0xFF; }
uint16_t io_read16(uint32_t addr) { (void)addr; return 0xFFFF; }
void io_write8(uint32_t addr, uint8_t value) { (void)addr; (void)value; }
void io_write16(uint32_t addr, uint16_t value)
{
  addr &= 0xFFFFFF;
  if ((addr == 0xC00000 || addr == 0xC00002) && vdp_byte_count + 2 <= sizeof vdp_bytes) {
    vdp_bytes[vdp_byte_count++] = (uint8_t)(value >> 8);
    vdp_bytes[vdp_byte_count++] = (uint8_t)value;
  }
}

int m68k_resume(struct cpu *c) { (void)c; return 0; }

void m68k_jump(struct cpu *c)
{
  switch (c->pc & 0xFFFFFFu) {
  case 0x00499Cu: fn_00499C(c); return;
  case 0x0049A6u: fn_0049A6(c); return;
  default:
    fprintf(stderr, "unknown jump to %06X\n", c->pc & 0xFFFFFFu);
    exit(3);
  }
}

void m68k_trap(struct cpu *c, uint32_t pc, const char *reason)
{
  (void)c;
  fprintf(stderr, "TRAP pc=%06X: %s\n", pc & 0xFFFFFFu, reason);
  exit(3);
}

void m68k_trap_unknown(struct cpu *c)
{
  fprintf(stderr, "TRAP unknown pc=%06X\n", c->pc & 0xFFFFFFu);
  exit(3);
}

static uint32_t parse_hex(const char *text)
{
  char *end = NULL;
  unsigned long value = strtoul(text, &end, 16);
  if (!end || *end != '\0') {
    fprintf(stderr, "bad hex value %s\n", text);
    exit(2);
  }
  return (uint32_t)value;
}

static void load_file(const char *path, uint32_t address, uint32_t length)
{
  if (length > 0x10000u - (address & 0xFFFFu)) {
    fprintf(stderr, "preload %s does not fit at %06X\n", path, address);
    exit(2);
  }
  FILE *data = fopen(path, "rb");
  if (!data) {
    fprintf(stderr, "cannot read %s\n", path);
    exit(2);
  }
  if (fread(&ram[address & 0xFFFFu], 1, length, data) != length) {
    fprintf(stderr, "short preload %s\n", path);
    exit(2);
  }
  fclose(data);
}

static void write_file(const char *path, uint32_t address, uint32_t length)
{
  FILE *file = fopen(path, "wb");
  if (!file) {
    fprintf(stderr, "cannot write %s\n", path);
    exit(2);
  }
  for (uint32_t index = 0; index < length; index++)
    if (fputc(ram[(address + index) & 0xFFFFu], file) == EOF) exit(2);
  fclose(file);
}

static void write_words(const char *path)
{
  FILE *file = fopen(path, "wb");
  if (!file) {
    fprintf(stderr, "cannot write %s\n", path);
    exit(2);
  }
  if (vdp_byte_count && fwrite(vdp_bytes, 1, vdp_byte_count, file) != vdp_byte_count)
    exit(2);
  fclose(file);
}

static void prepare(void)
{
  memset(&g_cpu, 0, sizeof g_cpu);
  memset(ram, 0, sizeof ram);
  g_cpu.cycle_end = INT64_MAX;
  g_cpu.a[7] = 0xFFFFFE00u;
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

  char line[2048];
  unsigned count = 0;
  while (fgets(line, sizeof line, jobs)) {
    char kind[32];
    if (sscanf(line, "%31s", kind) != 1 || kind[0] == '#') continue;
    if (strcmp(kind, "level") == 0) {
      unsigned level, length;
      char dir[1024];
      if (sscanf(line, "%31s %x %u %1023s", kind, &level, &length, dir) != 4)
        return 2;
      prepare();
      ram[0xE57D] = (uint8_t)level;
      fn_042BAE(&g_cpu);
      char path[1200];
      snprintf(path, sizeof path, "%s/palette.bin", dir);
      write_file(path, 0xEF60, 0x40);
      snprintf(path, sizeof path, "%s/objects.bin", dir);
      write_file(path, 0x9000, length);
      snprintf(path, sizeof path, "%s/state.bin", dir);
      write_file(path, 0xC200, 0x200);
    } else if (strcmp(kind, "walk") == 0) {
      unsigned length;
      char blob[1024], out[1024];
      if (sscanf(line, "%31s %u %1023s %1023s", kind, &length, blob, out) != 4)
        return 2;
      prepare();
      load_file(blob, 0x9000, length);
      g_cpu.a[3] = 0xFFFF9002u;
      fn_0425FE(&g_cpu);
      write_file(out, 0xC200, 0x200);
    } else if (strcmp(kind, "rowmap") == 0) {
      unsigned source;
      char out[1024];
      if (sscanf(line, "%31s %x %1023s", kind, &source, out) != 3)
        return 2;
      prepare();
      g_cpu.a[1] = source;
      g_cpu.a[2] = 0xFFFFA400u;
      fn_01430A(&g_cpu);
      write_file(out, 0xA400, 0x200);
    } else if (strcmp(kind, "palette") == 0) {
      unsigned stage;
      char out[1024];
      if (sscanf(line, "%31s %x %1023s", kind, &stage, out) != 3)
        return 2;
      prepare();
      ram[0xE500] = (uint8_t)stage;
      fn_014260(&g_cpu);
      write_file(out, 0xEF00, 0x40);
    } else if (strcmp(kind, "decompress") == 0) {
      unsigned source, dest, length;
      char out[1024];
      if (sscanf(line, "%31s %x %x %u %1023s", kind, &source, &dest, &length,
                 out) != 5)
        return 2;
      prepare();
      g_cpu.a[0] = source;
      g_cpu.a[1] = 0xFFFF0000u | (dest & 0xFFFFu);
      fn_004BBE(&g_cpu);
      write_file(out, dest, length);
    } else if (strcmp(kind, "tiles") == 0) {
      unsigned source;
      char out[1024];
      if (sscanf(line, "%31s %x %1023s", kind, &source, out) != 3)
        return 2;
      prepare();
      vdp_byte_count = 0;
      g_cpu.a[0] = source;
      g_cpu.a[4] = 0x00C00000u;
      fn_004916(&g_cpu);
      write_words(out);
      char span[1200];
      snprintf(span, sizeof span, "%s.span", out);
      write_file(span, 0xFA00, 0x600);
    } else {
      fprintf(stderr, "unknown job %s\n", kind);
      return 2;
    }
    count++;
  }
  fclose(jobs);
  printf("jobs=%u\n", count);
  return 0;
}
