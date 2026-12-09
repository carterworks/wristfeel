#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "movie.h"
#include "run.h"
#include "vdp.h"

#include <string.h>

uint8_t z80_ram[0x2000];

#define IO_VERSION_USA_NTSC 0xA0

enum {
  IO_REG_VERSION = 0x00,
  IO_REG_PORT_A_DATA = 0x01,
  IO_REG_PORT_B_DATA = 0x02,
  IO_REG_PORT_C_DATA = 0x03,
  IO_REG_PORT_A_CTRL = 0x04,
  IO_REG_PORT_B_CTRL = 0x05,
  IO_REG_PORT_C_CTRL = 0x06,
  IO_REG_PORT_A_TXDATA = 0x07,
  IO_REG_PORT_A_RXDATA = 0x08,
  IO_REG_PORT_A_SCTRL = 0x09,
  IO_REG_PORT_B_TXDATA = 0x0A,
  IO_REG_PORT_B_RXDATA = 0x0B,
  IO_REG_PORT_B_SCTRL = 0x0C,
  IO_REG_PORT_C_TXDATA = 0x0D,
  IO_REG_PORT_C_RXDATA = 0x0E,
  IO_REG_PORT_C_SCTRL = 0x0F,
  IO_REG_COUNT = 0x10,
};

static uint8_t io_reg[IO_REG_COUNT];
static unsigned pad_state[2];
static int zstate;

#define YM_BUSY_GRID_MCLK 42
#define YM_BUSY_MCLK 1344
#define YM_STATUS_BUSY 0x80

static int64_t ym_busy_end;

/* docs/hw/timing_spec_2.md section 3.7: the busy period starts on the next 42-mclk
   step after a data-port write. Only bit 7 is modelled; the game tests nothing else. */
static int64_t ym_busy_deadline(int64_t write_time)
{
  int64_t steps = (write_time + YM_BUSY_GRID_MCLK - 1) / YM_BUSY_GRID_MCLK;
  return steps * YM_BUSY_GRID_MCLK + YM_BUSY_MCLK;
}

void io_rebase_clock(int64_t delta)
{
  ym_busy_end -= delta;
}

void io_reset(void)
{
  memset(io_reg, 0, sizeof io_reg);
  io_reg[IO_REG_VERSION] = IO_VERSION_USA_NTSC;
  io_reg[IO_REG_PORT_A_TXDATA] = 0xFF;
  io_reg[IO_REG_PORT_B_TXDATA] = 0xFF;
  io_reg[IO_REG_PORT_C_TXDATA] = 0xFB;
  pad_state[0] = 0;
  pad_state[1] = 0;
  zstate = 0;
  ym_busy_end = 0;
  memset(z80_ram, 0, sizeof z80_ram);
}

void io_set_pad(int port, unsigned buttons)
{
  if (port < 0 || port > 1) return;
  pad_state[port] = buttons & 0xFF;
}

static uint8_t pad_read(unsigned port)
{
  unsigned data = io_reg[IO_REG_PORT_A_DATA + port];
  unsigned ctrl = io_reg[IO_REG_PORT_A_CTRL + port];
  unsigned mask = 0x80 | ctrl;
  unsigned buttons = pad_state[port];
  unsigned th = (ctrl & 0x40) ? ((data >> 6) & 1) : 1;
  unsigned pad;

  if (th) {
    pad = 0x7F;
    if (buttons & PAD_C) pad &= ~0x20;
    if (buttons & PAD_B) pad &= ~0x10;
    if (buttons & PAD_RIGHT) pad &= ~0x08;
    if (buttons & PAD_LEFT) pad &= ~0x04;
    if (buttons & PAD_DOWN) pad &= ~0x02;
    if (buttons & PAD_UP) pad &= ~0x01;
  } else {
    pad = 0x33;
    if (buttons & PAD_START) pad &= ~0x20;
    if (buttons & PAD_A) pad &= ~0x10;
    if (buttons & PAD_DOWN) pad &= ~0x02;
    if (buttons & PAD_UP) pad &= ~0x01;
  }

  return (uint8_t)((data & mask) | (pad & ~mask & 0xFF));
}

static uint8_t port_c_read(void)
{
  unsigned mask = 0x80 | io_reg[IO_REG_PORT_C_CTRL];
  return (uint8_t)((io_reg[IO_REG_PORT_C_DATA] & mask) | (0x7F & ~mask & 0xFF));
}

static uint8_t io_chip_read8(uint32_t addr)
{
  unsigned off = (addr >> 1) & 0x0F;

  switch (off) {
    case IO_REG_PORT_A_DATA: return pad_read(0);
    case IO_REG_PORT_B_DATA: return pad_read(1);
    case IO_REG_PORT_C_DATA: return port_c_read();
    default: return io_reg[off];
  }
}

static void io_chip_write8(uint32_t addr, uint8_t value)
{
  unsigned off = (addr >> 1) & 0x0F;

  switch (off) {
    case IO_REG_VERSION:
    case IO_REG_PORT_A_RXDATA:
    case IO_REG_PORT_B_RXDATA:
    case IO_REG_PORT_C_RXDATA:
      break;
    case IO_REG_PORT_A_SCTRL:
    case IO_REG_PORT_B_SCTRL:
    case IO_REG_PORT_C_SCTRL:
      io_reg[off] = value & 0xF8;
      break;
    default:
      io_reg[off] = value;
      break;
  }
}

static void zbusreq_write(int asserted)
{
  if (asserted) zstate |= 2;
  else zstate &= 1;
}

static void zreset_write(int asserted)
{
  if (asserted) zstate |= 1;
  else zstate &= 2;
}

static uint8_t z80_read8(uint32_t addr)
{
  g_cpu.cycles += MCLK_PER_CPU_CYCLE;
  switch ((addr >> 13) & 3) {
    case 0:
    case 1:
      return z80_ram[addr & 0x1FFF];
    case 2:
      if ((addr & 0x1FFF) == 0)
        return (uint8_t)(g_cpu.cycles < ym_busy_end ? YM_STATUS_BUSY : 0x00);
      return (uint8_t)((addr & 0x1FFF) < 4 ? 0x00 : 0xFF);
    default:
      return 0xFF;
  }
}

static void z80_write8(uint32_t addr, uint8_t value)
{
  g_cpu.cycles += MCLK_PER_CPU_CYCLE;
  switch ((addr >> 13) & 3) {
    case 0:
    case 1:
      z80_ram[addr & 0x1FFF] = value;
      break;
    case 2:
      if ((addr & 0x1FFF) < 4 && (addr & 1)) ym_busy_end = ym_busy_deadline(g_cpu.cycles);
      break;
    default:
      break;
  }
}

static int vdp_port(uint32_t addr, unsigned *off)
{
  unsigned block = (addr >> 16) & 0xFF;
  if (block != 0xC0 && block != 0xC8 && block != 0xD0 && block != 0xD8) return 0;
  if ((addr & 0xFFFF) >= 0x20) return 0;
  *off = addr & 0x1F;
  return 1;
}

static uint16_t vdp_read(uint32_t addr)
{
  switch (addr & 0x1C) {
    case 0x00: return vdp_read_data();
    case 0x04: return vdp_read_status();
    case 0x08:
    case 0x0C: return vdp_read_hv();
    default: return 0xFFFF;
  }
}

static void vdp_write(uint32_t addr, uint16_t value)
{
  switch (addr & 0x1C) {
    case 0x00: vdp_write_data(value); break;
    case 0x04: vdp_write_ctrl(value); break;
    default: break;
  }
}

uint8_t io_read8(uint32_t addr)
{
  unsigned off;

  if (addr < 0xA00000) return 0xFF;
  if (addr < 0xA10000) {
    if (zstate != 3) return 0xFF;
    return z80_read8(addr);
  }
  if (addr < 0xA20000) {
    unsigned page = (addr >> 8) & 0xFF;
    if (page == 0x00 && (addr & 0xE0) == 0) return io_chip_read8(addr);
    if (page == 0x11 && !(addr & 1)) return (uint8_t)(zstate == 3 ? 0x00 : 0x01);
    return 0xFF;
  }
  if (vdp_port(addr, &off)) {
    uint16_t word = vdp_read(addr);
    return (uint8_t)((addr & 1) ? word : (word >> 8));
  }
  return 0xFF;
}

uint16_t io_read16(uint32_t addr)
{
  unsigned off;

  if (addr < 0xA00000) return 0xFFFF;
  if (addr < 0xA10000) {
    if (zstate != 3) return 0xFFFF;
    uint8_t byte = z80_read8(addr);
    return (uint16_t)((byte << 8) | byte);
  }
  if (addr < 0xA20000) {
    unsigned page = (addr >> 8) & 0xFF;
    if (page == 0x00 && (addr & 0xE0) == 0) {
      uint8_t byte = io_chip_read8(addr);
      return (uint16_t)((byte << 8) | byte);
    }
    if (page == 0x11 && !(addr & 1)) return (uint16_t)(zstate == 3 ? 0x0000 : 0x0100);
    return 0xFFFF;
  }
  if (vdp_port(addr, &off)) return vdp_read(addr);
  return 0xFFFF;
}

void io_write8(uint32_t addr, uint8_t value)
{
  unsigned off;

  if (addr < 0xA00000) return;
  if (addr < 0xA10000) {
    if (zstate == 3) z80_write8(addr, value);
    return;
  }
  if (addr < 0xA20000) {
    unsigned page = (addr >> 8) & 0xFF;
    if (page == 0x00 && (addr & 0xE1) == 0x01) {
      io_chip_write8(addr, value);
      return;
    }
    if (page == 0x11 && !(addr & 1)) {
      zbusreq_write(value & 1);
      return;
    }
    if (page == 0x12 && !(addr & 1)) {
      zreset_write(value & 1);
      return;
    }
    return;
  }
  if (vdp_port(addr, &off)) vdp_write(addr, (uint16_t)((value << 8) | value));
}

void io_write16(uint32_t addr, uint16_t value)
{
  unsigned off;

  if (addr < 0xA00000) return;
  if (addr < 0xA10000) {
    if (zstate == 3) z80_write8(addr, (uint8_t)(value >> 8));
    return;
  }
  if (addr < 0xA20000) {
    unsigned page = (addr >> 8) & 0xFF;
    if (page == 0x00 && (addr & 0xE0) == 0) {
      io_chip_write8(addr, (uint8_t)value);
      return;
    }
    if (page == 0x11) {
      zbusreq_write((value >> 8) & 1);
      return;
    }
    if (page == 0x12) {
      zreset_write((value >> 8) & 1);
      return;
    }
    return;
  }
  if (vdp_port(addr, &off)) vdp_write(addr, value);
}
