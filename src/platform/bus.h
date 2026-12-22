#ifndef BUS_H
#define BUS_H

#include <stdint.h>

#define ROM_MAX 0x400000
extern uint8_t rom[ROM_MAX];
extern uint32_t rom_size;
extern uint8_t ram[0x10000];

int bus_load_rom(const char *path);

uint8_t io_read8(uint32_t addr);
uint16_t io_read16(uint32_t addr);
void io_write8(uint32_t addr, uint8_t value);
void io_write16(uint32_t addr, uint16_t value);

#ifdef M68K_BUS_EXTERN
uint8_t rd8(uint32_t addr);
uint16_t rd16(uint32_t addr);
uint32_t rd32(uint32_t addr);
void wr8(uint32_t addr, uint8_t value);
void wr16(uint32_t addr, uint16_t value);
void wr32(uint32_t addr, uint32_t value);
#else
static inline uint8_t rd8(uint32_t addr)
{
  addr &= 0xFFFFFF;
  if (addr < 0x400000) return addr < rom_size ? rom[addr] : 0xFF;
  if (addr >= 0xE00000) return ram[addr & 0xFFFF];
  if (addr >= 0xA00000) return io_read8(addr);
  return 0xFF;
}

static inline uint16_t rd16(uint32_t addr)
{
  addr &= 0xFFFFFF;
  if (addr >= 0xE00000) return (uint16_t)((ram[addr & 0xFFFF] << 8) | ram[(addr + 1) & 0xFFFF]);
  if (addr < 0x400000) return (uint16_t)((rd8(addr) << 8) | rd8(addr + 1));
  if (addr < 0xA00000) return 0xFFFF;
  return io_read16(addr);
}

static inline uint32_t rd32(uint32_t addr) { return ((uint32_t)rd16(addr) << 16) | rd16(addr + 2); }

static inline void wr8(uint32_t addr, uint8_t value)
{
  addr &= 0xFFFFFF;
  if (addr < 0x400000) return;
  if (addr >= 0xE00000) {
    ram[addr & 0xFFFF] = value;
    return;
  }
  if (addr >= 0xA00000) io_write8(addr, value);
}

static inline void wr16(uint32_t addr, uint16_t value)
{
  addr &= 0xFFFFFF;
  if (addr >= 0xE00000) {
    ram[addr & 0xFFFF] = (uint8_t)(value >> 8);
    ram[(addr + 1) & 0xFFFF] = (uint8_t)value;
    return;
  }
  if (addr < 0x400000) return;
  if (addr < 0xA00000) return;
  io_write16(addr, value);
}

static inline void wr32(uint32_t addr, uint32_t value)
{
  wr16(addr, (uint16_t)(value >> 16));
  wr16(addr + 2, (uint16_t)value);
}
#endif

#endif
