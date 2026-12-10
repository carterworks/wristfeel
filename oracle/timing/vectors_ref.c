/* The timing vectors on the reference: its objects (all of refemu but main.o)
   with a synthetic ROM whose vectors point into work RAM, one instruction per
   m68k_run() call, the counter and refresh deadline set by hand. */
#include "shared.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vectors.h"

t_config config;
uint8_t cart_size = 0xff;

void error(char *format, ...) { (void)format; }

int load_archive(char *filename, unsigned char *buffer, int maxsize, char *extension)
{
  FILE *f = fopen(filename, "rb");
  if (!f) return 0;
  int size = (int)fread(buffer, 1, (size_t)maxsize, f);
  fclose(f);
  if (extension) {
    size_t n = strlen(filename);
    strncpy(extension, n >= 3 ? filename + n - 3 : filename, 3);
    extension[3] = 0;
  }
  return size;
}

unsigned long crc32(unsigned long crc, const unsigned char *buf, unsigned int len)
{
  crc = ~crc & 0xffffffffu;
  while (len--) {
    crc ^= *buf++;
    for (int k = 0; k < 8; k++) crc = crc & 1 ? 0xedb88320u ^ (crc >> 1) : crc >> 1;
  }
  return ~crc & 0xffffffffu;
}

int refemu_input_update(void) { return 1; }

static uint32_t pixels[720 * 576];

static void defaults(void)
{
  config.psg_preamp = 150;
  config.fm_preamp = 100;
  config.hq_fm = 1;
  config.hq_psg = 1;
  config.ym2612 = YM2612_DISCRETE;
  config.ym2413 = 2;
  config.addr_error = 1;
  input.system[0] = SYSTEM_GAMEPAD;
  input.system[1] = SYSTEM_GAMEPAD;
  for (int i = 0; i < MAX_INPUTS; i++) config.input[i].padtype = DEVICE_PAD3B;
}

static void rom_put32(unsigned char *rom, unsigned offset, uint32_t value)
{
  rom[offset] = (unsigned char)(value >> 24);
  rom[offset + 1] = (unsigned char)(value >> 16);
  rom[offset + 2] = (unsigned char)(value >> 8);
  rom[offset + 3] = (unsigned char)value;
}

static void make_rom(const char *path)
{
  static unsigned char rom[0x100000];
  memset(rom, 0, sizeof rom);
  rom_put32(rom, 0x00, TV_STACK);
  rom_put32(rom, 0x04, 0x200);
  rom_put32(rom, 0x14, TV_HANDLER_PC);
  rom_put32(rom, 0x70, TV_HANDLER_PC);
  rom_put32(rom, 0x78, TV_HANDLER_PC);
  rom_put32(rom, 0x80, TV_HANDLER_PC);
  FILE *f = fopen(path, "wb");
  if (!f || fwrite(rom, sizeof rom, 1, f) != 1) {
    perror(path);
    exit(2);
  }
  fclose(f);
}

static void put16(uint32_t address, uint16_t value)
{
  *(uint16_t *)(work_ram + (address & 0xFFFE)) = value;
}

static void run_vector(const struct tv *v)
{
  memset(work_ram, 0, 0x10000);
  for (int i = 0; i < v->code_len; i++) put16(TV_TEST_PC + 2u * (unsigned)i, v->code[i]);
  put16(TV_TEST_PC + 2u * (unsigned)v->code_len, 0x4E71);
  put16(TV_HANDLER_PC, 0x4E71);
  put16(TV_HANDLER_PC + 2, 0x4E71);
  for (int i = 0; i < 4; i++) put16(TV_DATA - 2 + 2u * (unsigned)i, v->data[i]);

  for (int i = 0; i < 8; i++) {
    m68k_set_reg((m68k_register_t)(M68K_REG_D0 + i), 0x11111110u + 2u * (unsigned)i);
    m68k_set_reg((m68k_register_t)(M68K_REG_A0 + i), TV_DATA + 0x100u * (unsigned)i);
  }
  m68k_set_reg(M68K_REG_D0, v->d0);
  m68k_set_reg(M68K_REG_D1, v->d1);
  m68k_set_reg(M68K_REG_D2, v->d2);
  m68k_set_reg(M68K_REG_SR, v->sr);
  m68k_set_reg(M68K_REG_A7, TV_STACK);
  m68k_set_reg(M68K_REG_PC, TV_TEST_PC);
  m68k_set_irq((unsigned)v->irq);
  m68k.stopped = 0;
  m68k.cycles = v->start;
  m68k.refresh_cycles = v->start + v->deadline_offset;
  m68k.cycle_end = 0;

  for (int step = 0; step < 4; step++) {
    if (((uint32_t)m68k_get_reg(M68K_REG_PC) & 0xFFFFFF) == v->stop) break;
    m68k.cycle_end = 0;
    m68k_run(m68k.cycles + 1);
  }
  tv_print(stdout, v, m68k.cycles - v->start, m68k.refresh_cycles,
           (uint32_t)m68k_get_reg(M68K_REG_D0), (uint16_t)m68k_get_reg(M68K_REG_SR),
           (uint32_t)m68k_get_reg(M68K_REG_PC) & 0xFFFFFF);
}

int main(int argc, char **argv)
{
  if (argc != 2) {
    fprintf(stderr, "usage: %s SCRATCH_ROM_PATH\n", argv[0]);
    return 2;
  }
  make_rom(argv[1]);
  defaults();
  system_bios = 0;
  memset(&bitmap, 0, sizeof bitmap);
  bitmap.width = 720;
  bitmap.height = 576;
  bitmap.pitch = 720 * 4;
  bitmap.data = (uint8 *)pixels;
  if (!load_rom(argv[1])) {
    fprintf(stderr, "vectors_ref: cannot load %s\n", argv[1]);
    return 2;
  }
  audio_init(48000, 0);
  system_init();
  system_reset();

  tv_build();
  for (int i = 0; i < tv_count; i++) run_vector(&tv_list[i]);
  return 0;
}
