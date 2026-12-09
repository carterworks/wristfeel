#include "vdp.h"
#include "hw.h"
#include "bus.h"
#include "m68k.h"

#include <stdio.h>
#include <string.h>

static const char *cur_name;
static int failures;

#define REQUIRE(cond, msg) do { \
  if (!(cond)) { printf("NOT OK %s: %s\n", cur_name, msg); return 1; } \
} while (0)

static int scanline;
static int line_mclk;
static int update_irq_calls;

int hw_scanline(void) { return scanline; }
int hw_line_mclk(void) { return line_mclk; }
void hw_update_irq(void) { update_irq_calls++; }
void hw_sync(struct cpu *c) { (void)c; }
void hw_irq_ack(struct cpu *c, int level) { (void)c; (void)level; }

/* vdp.h is owned by another task; the DMA update point is private to vdp_io.c. */
void vdp_dma_update(int64_t cycles, int64_t line_start, int frame_h);

uint8_t io_read8(uint32_t addr) { return (uint8_t)addr; }
uint16_t io_read16(uint32_t addr) { return (uint16_t)addr; }
void io_write8(uint32_t addr, uint8_t value) { (void)addr; (void)value; }
void io_write16(uint32_t addr, uint16_t value) { (void)addr; (void)value; }

const struct m68k_func m68k_functab[1];
const unsigned m68k_functab_len = 0;

static void fresh(void)
{
  memset(&g_cpu, 0, sizeof g_cpu);
  vdp_reset();
  scanline = 0;
  line_mclk = 0;
  update_irq_calls = 0;
}

static void mode5(void)
{
  vdp_write_ctrl(0x8104);
}

static int test_register_write(void)
{
  cur_name = "reg-write-stores-value-and-ignores-index-above-23";
  fresh();
  vdp_write_ctrl(0x8134);
  REQUIRE(vdp.reg[1] == 0x34, "reg[1] value");
  vdp_write_ctrl(0x8F02);
  REQUIRE(vdp.reg[15] == 2, "reg[15] value");
  vdp.reg[23] = 0x5A;
  vdp_write_ctrl(0x9855);
  REQUIRE(vdp.reg[23] == 0x5A, "index 24 was stored");
  REQUIRE(vdp.reg[0] == 0x00, "index 24 changed reg[0]");
  return 0;
}

static int test_vram_write(void)
{
  cur_name = "vram-word-write-stores-big-endian-and-advances-by-reg15";
  fresh();
  mode5();
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0000);
  vdp_write_data(0x1234);
  vdp_write_data(0x5678);
  REQUIRE(vdp.vram[0] == 0x12 && vdp.vram[1] == 0x34, "first word bytes");
  REQUIRE(vdp.vram[2] == 0x56 && vdp.vram[3] == 0x78, "second word bytes");
  REQUIRE(vdp.addr == 4, "address after two words");
  return 0;
}

static int test_vram_odd(void)
{
  cur_name = "vram-odd-address-writes-the-word-byte-swapped";
  fresh();
  mode5();
  vdp_write_ctrl(0x4001);
  vdp_write_ctrl(0x0000);
  vdp_write_data(0xABCD);
  REQUIRE(vdp.vram[0] == 0xCD, "low byte at even address");
  REQUIRE(vdp.vram[1] == 0xAB, "high byte at odd address");
  return 0;
}

static int test_cram_write(void)
{
  cur_name = "cram-write-masks-0eee-and-wraps-at-64-entries";
  fresh();
  mode5();
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0000);
  vdp_write_data(0x0FFF);
  REQUIRE(vdp.cram[0] == 0x0EEE, "cram[0] masked to 0x0EEE");
  vdp_write_ctrl(0xC07E);
  vdp_write_ctrl(0x0000);
  vdp_write_data(0x0E0E);
  REQUIRE(vdp.cram[63] == 0x0E0E, "last cram entry");
  vdp_write_data(0x0246);
  REQUIRE(vdp.cram[0] == 0x0246, "address 0x80 wrapped to entry 0");
  return 0;
}

static int test_vsram_write(void)
{
  cur_name = "vsram-write-masks-07ff-and-ignores-addresses-above-79";
  fresh();
  mode5();
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0010);
  vdp_write_data(0xFFFF);
  REQUIRE(vdp.vsram[0] == 0x07FF, "vsram[0] masked to 0x07FF");
  vdp_write_ctrl(0x404E);
  vdp_write_ctrl(0x0010);
  vdp_write_data(0x0111);
  REQUIRE(vdp.vsram[39] == 0x0111, "last vsram entry");
  vdp_write_ctrl(0x4050);
  vdp_write_ctrl(0x0010);
  vdp_write_data(0x0222);
  REQUIRE(vdp.vsram[39] == 0x0111, "address 80 was written");
  REQUIRE(vdp.addr == 0x50, "address still increments by reg15");
  return 0;
}

static int test_command_latch(void)
{
  cur_name = "status-read-and-data-write-cancel-a-pending-command";
  fresh();
  mode5();
  vdp_write_ctrl(0x4000);
  REQUIRE(vdp.cmd_pending == 1, "first word armed the latch");
  (void)vdp_read_status();
  REQUIRE(vdp.cmd_pending == 0, "status read left the latch armed");
  vdp_write_ctrl(0x0000);
  REQUIRE(vdp.code == 0, "word after the status read was not a first word");
  REQUIRE(vdp.addr == 0, "address after the first word");
  REQUIRE(vdp.cmd_pending == 1, "new first word armed the latch");
  vdp_write_data(0x1234);
  REQUIRE(vdp.cmd_pending == 0, "data write left the latch armed");
  return 0;
}

static int test_vram_read(void)
{
  cur_name = "vram-read-returns-big-endian-words-in-order";
  fresh();
  mode5();
  vdp.vram[0] = 0x12;
  vdp.vram[1] = 0x34;
  vdp.vram[2] = 0x56;
  vdp.vram[3] = 0x78;
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x0000);
  vdp_write_ctrl(0x0000);
  REQUIRE(vdp_read_data() == 0x1234, "first word");
  REQUIRE(vdp_read_data() == 0x5678, "second word");
  REQUIRE(vdp.addr == 4, "read address advanced");
  return 0;
}

static int test_dma_fill(void)
{
  cur_name = "dma-fill-writes-the-high-byte-from-the-post-write-address";
  fresh();
  vdp_write_ctrl(0x8114);
  vdp_write_ctrl(0x9310);
  vdp_write_ctrl(0x9780);
  vdp_write_ctrl(0x8F01);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAA00);
  /* The data-port write stores 0xAA00 at 0 and leaves addr 1; the fill then
     writes length 0x10 bytes of the word's high byte at 1..0x10, addr 0x11. */
  REQUIRE(vdp.vram[0] == 0xAA, "word written by the data port");
  for (int i = 1; i <= 0x10; i++)
    REQUIRE(vdp.vram[i] == 0xAA, "filled byte");
  REQUIRE(vdp.vram[0x11] == 0x00, "fill wrote past its length");
  REQUIRE(vdp.addr == 0x11, "final address is start plus length");
  REQUIRE(vdp.reg[19] == 0 && vdp.reg[20] == 0, "length registers cleared");
  return 0;
}

static int test_dma_fill_spreads(void)
{
  cur_name = "dma-fill-transfers-one-blanking-budget-per-update-and-clears-registers-at-the-end";
  fresh();
  vdp_write_ctrl(0x8114);
  vdp_write_ctrl(0x9300);
  vdp_write_ctrl(0x9402);
  vdp_write_ctrl(0x9780);
  vdp_write_ctrl(0x8F01);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAA00);

  /* 0x200 bytes at 166 per blank line: the arming write moves 164 (the initial
     data-port write costs two slots), the first vdp_dma_update another 166. */
  REQUIRE(vdp.addr == 1 + 164, "first budget transferred");
  REQUIRE(vdp.reg[19] == 0x00 && vdp.reg[20] == 0x02,
          "length registers changed before the transfer finished");
  REQUIRE(vdp.reg[21] == 0x00 && vdp.reg[22] == 0x00,
          "source registers changed before the transfer finished");

  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 1 + 164 + 166, "second budget transferred");
  vdp_dma_update(6840, 6840, 224);
  REQUIRE(vdp.addr == 1 + 164 + 166 + 166, "third budget transferred");
  REQUIRE(vdp.reg[19] == 0x00 && vdp.reg[20] == 0x02, "length changed early");

  vdp_dma_update(10260, 10260, 224);
  REQUIRE(vdp.addr == 1 + 0x200, "fill wrote exactly its length");
  REQUIRE(vdp.reg[19] == 0 && vdp.reg[20] == 0, "length cleared at the end");
  REQUIRE(vdp.reg[21] == 0x00 && vdp.reg[22] == 0x02,
          "source advanced by the transferred length");
  return 0;
}

static int test_fifo_slots(void)
{
  cur_name = "fifo-schedules-vram-words-in-the-measured-h40-access-slots";
  fresh();
  vdp_write_ctrl(0x8164);
  vdp_write_ctrl(0x8C01);
  vdp.status &= (uint16_t)~0x08;
  g_cpu.cycles = 0;
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0000);

  /* Free-running writes are scheduled at 820/1076/1460/1844 mclk; the fifth one
     finds four entries pending and stalls the CPU until the first slot at 820. */
  for (int i = 0; i < 4; i++) {
    vdp_write_data(0x1234);
    REQUIRE(g_cpu.cycles == 0, "cpu stalled while the fifo had room");
  }
  vdp_write_data(0x1234);
  REQUIRE(g_cpu.cycles == 826, "cpu not stalled to the oldest pending slot");
  return 0;
}

static int test_dma_68k_to_vram(void)
{
  cur_name = "dma-68k-to-vram-copies-ram-words-and-charges-cpu-time";
  fresh();
  memset(ram, 0, sizeof ram);
  for (int i = 0; i < 8; i++) wr16(0xFF8000 + 2 * i, (uint16_t)(0x1000 + i));

  vdp_write_ctrl(0x8114);
  vdp_write_ctrl(0x9308);
  vdp_write_ctrl(0x9500);
  vdp_write_ctrl(0x96C0);
  vdp_write_ctrl(0x977F);
  vdp_write_ctrl(0x8F02);

  int64_t before = g_cpu.cycles;
  vdp_write_ctrl(0x6000);
  vdp_write_ctrl(0x0080);

  for (int i = 0; i < 8; i++) {
    uint16_t w = (uint16_t)(0x1000 + i);
    REQUIRE(vdp.vram[0x2000 + 2 * i] == (uint8_t)(w >> 8), "high byte");
    REQUIRE(vdp.vram[0x2001 + 2 * i] == (uint8_t)w, "low byte");
  }
  REQUIRE(g_cpu.cycles > before, "68k time was not charged");
  REQUIRE(vdp.reg[19] == 0 && vdp.reg[20] == 0, "length registers cleared");
  /* Source register 0x7FC000 is 0xFF8000/2; 8 words advance it to 0x7FC008. */
  REQUIRE(vdp.reg[21] == 0x08 && vdp.reg[22] == 0xC0,
          "source advanced by the length");
  REQUIRE(vdp.addr == 0x2010, "destination advanced by reg15 per word");
  return 0;
}

static int test_dma_68k_to_cram(void)
{
  cur_name = "dma-68k-to-cram-masks-each-word-to-0eee";
  fresh();
  memset(ram, 0, sizeof ram);
  for (int i = 0; i < 16; i++) wr16(0xFF8000 + 2 * i, 0x0FFF);

  vdp_write_ctrl(0x8114);
  vdp_write_ctrl(0x9310);
  vdp_write_ctrl(0x9500);
  vdp_write_ctrl(0x96C0);
  vdp_write_ctrl(0x977F);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);

  for (int i = 0; i < 16; i++)
    REQUIRE(vdp.cram[i] == 0x0EEE, "cram word");
  REQUIRE(vdp.cram[16] == 0, "copy wrote past its length");
  return 0;
}

static int test_dma_copy(void)
{
  cur_name = "dma-copy-moves-vram-bytes-from-the-source-registers";
  fresh();
  vdp_write_ctrl(0x8114);
  for (int i = 0; i < 8; i++) vdp.vram[0x100 + i] = (uint8_t)(i + 1);
  vdp_write_ctrl(0x9308);
  vdp_write_ctrl(0x9500);
  vdp_write_ctrl(0x9601);
  vdp_write_ctrl(0x97C0);
  vdp_write_ctrl(0x8F01);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x00C0);
  for (int i = 0; i < 8; i++) {
    REQUIRE(vdp.vram[i] == (uint8_t)(i + 1), "copied byte");
    REQUIRE(vdp.vram[0x100 + i] == (uint8_t)(i + 1), "source modified");
  }
  REQUIRE(vdp.addr == 8, "destination address");
  /* Copy source registers hold the byte address 0x0100, advanced to 0x0108. */
  REQUIRE(vdp.reg[21] == 0x08 && vdp.reg[22] == 0x01,
          "source register advanced");
  REQUIRE(vdp.reg[19] == 0 && vdp.reg[20] == 0, "length registers cleared");
  return 0;
}

static int test_status(void)
{
  cur_name = "status-read-vblank-latch-fifo-empty-and-clear-on-read";
  fresh();
  vdp_write_ctrl(0x8144);
  scanline = 100;
  line_mclk = 0;
  g_cpu.cycles = 0;

  uint16_t s = vdp_read_status();
  REQUIRE((s & 0x08) == 0, "vblank set outside blanking");
  REQUIRE((s & 0x200) != 0, "fifo not empty after no writes");

  vdp.status |= 0x08;
  s = vdp_read_status();
  REQUIRE((s & 0x08) != 0, "vblank latch not returned");

  vdp.status = 0x00E8;
  s = vdp_read_status();
  REQUIRE((s & 0x20) != 0, "sprite collision not returned by the read");
  REQUIRE((s & 0x40) != 0, "sprite overflow not returned by the read");
  REQUIRE((vdp.status & 0x20) == 0, "sprite collision not cleared");
  REQUIRE((vdp.status & 0x40) == 0, "sprite overflow not cleared");
  REQUIRE((vdp.status & 0x08) != 0, "vblank latch cleared by the read");
  REQUIRE((vdp.status & 0x80) != 0, "vint flag cleared by the read");
  REQUIRE((s & 0xFC00) == 0, "status returned bits above bit 9");

  vdp_write_ctrl(0x8104);
  s = vdp_read_status();
  REQUIRE((s & 0x08) != 0, "vblank not forced while display is off");
  return 0;
}

static int test_irq(void)
{
  cur_name = "irq-level-follows-pending-flags-enables-and-ack-order";
  fresh();
  vdp.vint_pending = 1;
  REQUIRE(vdp_irq_level() == 0, "pending vint without enable raised a level");

  update_irq_calls = 0;
  vdp_write_ctrl(0x8164);
  REQUIRE(update_irq_calls > 0, "enabling vint did not notify the scheduler");
  REQUIRE(vdp_irq_level() == 6, "enabled pending vint is level 6");

  vdp.vint_pending = 0;
  vdp.hint_pending = 1;
  vdp_write_ctrl(0x8010);
  REQUIRE(vdp_irq_level() == 4, "enabled pending hint is level 4");

  vdp.vint_pending = 1;
  REQUIRE(vdp_irq_level() == 6, "vint does not win over hint");

  vdp.status |= 0x80;
  vdp_irq_ack(6);
  REQUIRE(vdp.vint_pending == 0, "vint not acknowledged");
  REQUIRE((vdp.status & 0x80) == 0, "status vint flag not cleared");
  REQUIRE(vdp.hint_pending == 1, "hint cleared by the vint ack");
  REQUIRE(vdp_irq_level() == 4, "ack did not fall back to hint");

  vdp_irq_ack(4);
  REQUIRE(vdp.hint_pending == 0, "hint not acknowledged");
  REQUIRE(vdp_irq_level() == 0, "level left after both acks");
  return 0;
}

static int test_hv(void)
{
  cur_name = "hv-h40-h32-counter-mapping-and-ntsc-vcounter-wrap";
  fresh();
  vdp_write_ctrl(0x8144);
  vdp_write_ctrl(0x8C01);
  scanline = 0x40;
  line_mclk = 0;

  uint16_t hv = vdp_read_hv();
  REQUIRE((hv >> 8) == 0x40, "vertical counter");
  REQUIRE((hv & 0xFF) == 0xA5, "h40 counter at hint offset 0");

  line_mclk = 272;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xB6, "h40 counter 0xB6");
  line_mclk = 280;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE4, "h40 counter jumps to 0xE4");
  line_mclk = 288;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE5, "h40 hsync run 0xE5");
  line_mclk = 304;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE6, "h40 hsync run 0xE6");
  line_mclk = 320;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE6, "h40 hsync run 0xE6 ends at 320");
  line_mclk = 321;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE7, "h40 hsync run 0xE7");
  line_mclk = 341;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE8, "h40 hsync run 0xE8");
  line_mclk = 651;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xF7, "h40 hsync run 0xF7 ends at 651");
  line_mclk = 652;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xF8, "h40 returns to 16 mclk counts");
  line_mclk = 764;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xFF, "h40 counter 0xFF");
  line_mclk = 780;
  REQUIRE((vdp_read_hv() & 0xFF) == 0x00, "h40 counter wraps to 0x00");
  line_mclk = 3404;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xA4, "h40 counter 0xA4 at the end of the line");

  vdp_write_ctrl(0x8C00);
  line_mclk = 0;
  REQUIRE((vdp_read_hv() & 0xFF) == 0x85, "h32 counter at hint offset 0");
  line_mclk = 300;
  REQUIRE((vdp_read_hv() & 0xFF) == 0xE9, "h32 counter jumps to 0xE9");
  line_mclk = 760;
  REQUIRE((vdp_read_hv() & 0xFF) == 0x00, "h32 counter wraps to 0x00");

  scanline = 0xEA;
  line_mclk = 0;
  REQUIRE((vdp_read_hv() >> 8) == 0xEA, "ntsc line 0xEA");
  scanline = 0xEB;
  REQUIRE((vdp_read_hv() >> 8) == 0xE5, "ntsc v counter overflow");
  return 0;
}

static void set_pos(int64_t t)
{
  g_cpu.cycles = t;
  line_mclk = (int)(t % MCLK_PER_LINE);
}

static void active_display(int h40)
{
  fresh();
  vdp_write_ctrl(0x8154);
  vdp_write_ctrl((uint16_t)(0x8C00 | (h40 ? 1 : 0)));
  vdp_write_ctrl(0x8F02);
}

static void select_vram(void)
{
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0000);
}

static void select_cram(void)
{
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0000);
}

static int64_t fifo_empty_from(int64_t from)
{
  for (int64_t t = from; t < from + 4 * MCLK_PER_LINE; t++) {
    set_pos(t);
    if (vdp_read_status() & 0x200) return t;
  }
  return -1;
}

static int64_t fifo_not_full_from(int64_t from)
{
  for (int64_t t = from; t < from + 4 * MCLK_PER_LINE; t++) {
    set_pos(t);
    if (!(vdp_read_status() & 0x100)) return t;
  }
  return -1;
}

static int test_spec_2_7_single_writes(void)
{
  static const struct { int h40, cram, off; int64_t completion; } cases[] = {
    { 1, 0, 0, 820 }, { 1, 0, 351, 820 }, { 1, 0, 352, 948 },
    { 1, 1, 0, 352 }, { 1, 1, 352, 820 },
    { 1, 0, 3364, 3772 }, { 1, 0, 3380, 4240 },
    { 0, 0, 0, 510 }, { 0, 1, 0, 230 }, { 0, 0, 3370, 3930 },
  };
  char msg[128];

  cur_name = "spec-2.7-single-write-completion-slots";
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    active_display(cases[i].h40);
    if (cases[i].cram) select_cram();
    else select_vram();
    set_pos(cases[i].off);
    vdp_write_data(0x1234);
    int64_t got = fifo_empty_from(g_cpu.cycles);
    if (got != cases[i].completion) {
      snprintf(msg, sizeof msg, "case %u completion %lld, expected %lld",
               i, (long long)got, (long long)cases[i].completion);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_2_7_bursts_and_stall(void)
{
  static const struct { int h40, count; int64_t empty; } runs[] = {
    { 1, 2, 1076 }, { 1, 3, 1460 }, { 1, 4, 1844 },
    { 0, 2, 970 }, { 0, 3, 1450 }, { 0, 4, 1770 },
  };
  char msg[128];

  cur_name = "spec-2.7-burst-completions-full-and-empty-bits";
  for (unsigned i = 0; i < sizeof runs / sizeof runs[0]; i++) {
    active_display(runs[i].h40);
    select_vram();
    set_pos(0);
    for (int n = 0; n < runs[i].count; n++) vdp_write_data(0x1111);
    int64_t empty = fifo_empty_from(g_cpu.cycles);
    if (empty != runs[i].empty) {
      snprintf(msg, sizeof msg, "run %u empty at %lld, expected %lld",
               i, (long long)empty, (long long)runs[i].empty);
      REQUIRE(0, msg);
    }
  }

  cur_name = "spec-2.7-four-writes-clear-full-at-the-oldest-slot";
  active_display(1);
  select_vram();
  set_pos(0);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  REQUIRE(fifo_not_full_from(g_cpu.cycles) == 820, "H40 full cleared late");
  active_display(0);
  select_vram();
  set_pos(0);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  REQUIRE(fifo_not_full_from(g_cpu.cycles) == 510, "H32 full cleared late");

  cur_name = "spec-2.7-fifth-write-holds-the-cpu-to-the-oldest-slot";
  active_display(1);
  select_vram();
  set_pos(0);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  vdp_write_data(0x2222);
  REQUIRE(g_cpu.cycles == 826, "H40 hold mclk");
  REQUIRE(fifo_not_full_from(826) == 1076, "H40 full until 1076");
  REQUIRE(fifo_empty_from(1076) == 2100, "H40 empty at 2100");

  active_display(0);
  select_vram();
  set_pos(0);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  vdp_write_data(0x2222);
  REQUIRE(g_cpu.cycles == 511, "H32 hold mclk");
  REQUIRE(fifo_not_full_from(511) == 970, "H32 full until 970");
  REQUIRE(fifo_empty_from(970) == 2250, "H32 empty at 2250");

  cur_name = "spec-2.7-line-end-wrap-and-fifth-write-hold";
  active_display(1);
  select_vram();
  set_pos(3400);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  REQUIRE(fifo_empty_from(3400) == 5264, "H40 wrap four writes");
  active_display(1);
  select_vram();
  set_pos(3400);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  vdp_write_data(0x2222);
  REQUIRE(g_cpu.cycles == 4242, "H40 wrap hold mclk");
  REQUIRE(fifo_not_full_from(4242) == 4496, "H40 wrap full until 4496");
  REQUIRE(fifo_empty_from(4496) == 5520, "H40 wrap empty at 5520");
  return 0;
}

static int test_spec_2_7_cram_and_h32_sequences(void)
{
  static const struct { int h40, cram, off, count; int64_t empty; } runs[] = {
    { 1, 1, 3400, 1, 3772 }, { 1, 1, 3400, 2, 4240 }, { 1, 1, 3400, 3, 4368 },
    { 0, 0, 3399, 1, 3930 }, { 0, 0, 3399, 2, 4390 }, { 0, 0, 3399, 3, 4870 },
  };
  char msg[128];

  cur_name = "spec-2.7-cram-single-slot-and-h32-wrap-sequences";
  for (unsigned i = 0; i < sizeof runs / sizeof runs[0]; i++) {
    active_display(runs[i].h40);
    if (runs[i].cram) select_cram();
    else select_vram();
    set_pos(runs[i].off);
    for (int n = 0; n < runs[i].count; n++) vdp_write_data(0x1111);
    int64_t empty = fifo_empty_from(g_cpu.cycles);
    if (empty != runs[i].empty) {
      snprintf(msg, sizeof msg, "run %u empty at %lld, expected %lld",
               i, (long long)empty, (long long)runs[i].empty);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_2_7_spaced_writes(void)
{
  static const int offsets[4] = { 500, 1000, 1600, 2100 };
  static const int64_t completions[4] = { 1076, 1332, 1972, 2484 };
  char msg[128];

  cur_name = "spec-2.7-second-write-uses-the-first-free-slot-after-the-newest";
  for (unsigned i = 0; i < 4; i++) {
    active_display(1);
    select_vram();
    set_pos(0);
    vdp_write_data(0x1111);
    set_pos(offsets[i]);
    vdp_write_data(0x2222);
    int64_t empty = fifo_empty_from(g_cpu.cycles);
    if (empty != completions[i]) {
      snprintf(msg, sizeof msg, "second write at %d completed at %lld, expected %lld",
               offsets[i], (long long)empty, (long long)completions[i]);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_2_6_blanking_and_display_off(void)
{
  cur_name = "spec-2.6-vblank-data-writes-take-no-slot-time";
  active_display(1);
  vdp.status |= 0x08;
  set_pos(500);
  for (int n = 0; n < 6; n++) vdp_write_data(0x1111);
  REQUIRE(g_cpu.cycles == 500, "vblank write moved the cpu");
  REQUIRE(vdp_read_status() == 0x20C, "H40 vblank status");

  cur_name = "spec-2.6-display-off-data-writes-take-no-slot-time";
  fresh();
  vdp_write_ctrl(0x8114);
  vdp_write_ctrl(0x8C01);
  set_pos(500);
  for (int n = 0; n < 6; n++) vdp_write_data(0x1111);
  REQUIRE(g_cpu.cycles == 500, "display-off write moved the cpu");
  REQUIRE(vdp_read_status() == 0x20C, "H40 display-off status");

  cur_name = "spec-2.6-h32-vblank-data-writes-take-no-slot-time";
  active_display(0);
  vdp.status |= 0x08;
  set_pos(500);
  for (int n = 0; n < 6; n++) vdp_write_data(0x1111);
  REQUIRE(g_cpu.cycles == 500, "H32 vblank write moved the cpu");
  REQUIRE(vdp_read_status() == 0x20C, "H32 vblank status");
  return 0;
}

static int test_spec_3_4_hblank_windows(void)
{
  static const struct { int h40, off; uint16_t value; } cases[] = {
    { 1, 0, 0x200 }, { 1, 227, 0x200 }, { 1, 228, 0x204 },
    { 1, 871, 0x204 }, { 1, 872, 0x200 },
    { 0, 279, 0x200 }, { 0, 280, 0x204 }, { 0, 859, 0x204 }, { 0, 860, 0x200 },
  };
  char msg[128];

  cur_name = "spec-3.4-hblank-bit-window-edges";
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    active_display(cases[i].h40);
    set_pos(cases[i].off);
    uint16_t got = vdp_read_status();
    if (got != cases[i].value) {
      snprintf(msg, sizeof msg, "case %u returned %03X, expected %03X",
               i, got, cases[i].value);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_3_4_vblank_and_display_off(void)
{

  cur_name = "spec-3.4-vblank-latch-and-display-off-force";
  active_display(1);
  vdp.status |= 0x08;
  set_pos(100);
  REQUIRE(vdp_read_status() == 0x208, "vblank outside hblank");
  set_pos(500);
  REQUIRE(vdp_read_status() == 0x20C, "vblank inside hblank");

  fresh();
  vdp_write_ctrl(0x8114);
  vdp_write_ctrl(0x8C01);
  set_pos(0);
  REQUIRE(vdp_read_status() == 0x208, "display off outside hblank");
  set_pos(228);
  REQUIRE(vdp_read_status() == 0x20C, "display off inside hblank");
  return 0;
}

static int test_spec_3_4_latched_bits(void)
{
  cur_name = "spec-3.4-sprite-latches-are-returned-and-cleared";
  fresh();
  vdp_write_ctrl(0x8154);
  vdp.status = 0x00E8;
  uint16_t s = vdp_read_status();
  REQUIRE(s == 0x2E8, "latched status value");
  REQUIRE(vdp.status == 0x088, "sprite latches not cleared");
  REQUIRE((s & 0xFC00) == 0, "bits above 9 returned");

  cur_name = "spec-3.4-vint-latch-is-returned-but-not-cleared";
  fresh();
  vdp_write_ctrl(0x8154);
  vdp.status = 0x80;
  REQUIRE(vdp_read_status() == 0x280, "first vint read");
  REQUIRE(vdp_read_status() == 0x280, "second vint read");
  REQUIRE((vdp.status & 0x80) != 0, "vint latch cleared by the read");

  cur_name = "spec-3.4-status-word-is-masked-to-ten-bits";
  fresh();
  vdp_write_ctrl(0x8154);
  vdp.status = 0xF3FC;
  set_pos(0);
  REQUIRE(vdp_read_status() == 0x03FC, "masked status");
  return 0;
}

static void dma_begin(int h40, int display, int blank)
{
  fresh();
  vdp_write_ctrl(0x8000);
  vdp_write_ctrl((uint16_t)(0x8100 | (display ? 0x54 : 0x14)));
  vdp_write_ctrl((uint16_t)(0x8C00 | (h40 ? 1 : 0)));
  vdp_write_ctrl(0x8F02);
  vdp.status = blank ? 0x08 : 0x00;
  vdp_dma_update(0, 0, 224);
  set_pos(0);
}

static void dma_regs(int length, int source, uint8_t reg23)
{
  vdp_write_ctrl((uint16_t)(0x9300 | (length & 0xFF)));
  vdp_write_ctrl((uint16_t)(0x9400 | ((length >> 8) & 0xFF)));
  vdp_write_ctrl((uint16_t)(0x9500 | (source & 0xFF)));
  vdp_write_ctrl((uint16_t)(0x9600 | ((source >> 8) & 0xFF)));
  vdp_write_ctrl((uint16_t)(0x9700 | reg23));
}

static int dma_length_now(void)
{
  return (vdp.reg[20] << 8) | vdp.reg[19];
}

static int test_spec_3_4_fifo_bits_and_busy(void)
{

  cur_name = "spec-3.4-fifo-bits-after-a-four-word-burst";
  active_display(1);
  select_vram();
  set_pos(0);
  for (int n = 0; n < 4; n++) vdp_write_data(0x1111);
  REQUIRE((vdp_read_status() & 0x300) == 0x100, "full at 0");
  set_pos(820);
  REQUIRE((vdp_read_status() & 0x300) == 0x000, "neither at 820");
  set_pos(1844);
  REQUIRE((vdp_read_status() & 0x300) == 0x200, "empty at 1844");

  cur_name = "spec-3.4-fifo-bits-after-a-five-word-burst";
  active_display(1);
  select_vram();
  set_pos(0);
  for (int n = 0; n < 5; n++) vdp_write_data(0x1111);
  REQUIRE((vdp_read_status() & 0x300) == 0x100, "full after the hold");
  set_pos(1076);
  REQUIRE((vdp_read_status() & 0x300) == 0x000, "neither at 1076");
  set_pos(2100);
  REQUIRE((vdp_read_status() & 0x300) == 0x200, "empty at 2100");

  cur_name = "spec-3.4-fill-busy-latch-clears-after-the-last-budget";
  dma_begin(1, 1, 0);
  dma_regs(0x40, 0, 0x80);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  set_pos(0);
  REQUIRE((vdp_read_status() & 0x302) == 0x002, "fill busy at 0");
  vdp_dma_update(3420, 3420, 224);
  vdp_dma_update(6840, 6840, 224);
  vdp_dma_update(10260, 10260, 224);
  set_pos(12539);
  REQUIRE((vdp_read_status() & 0x02) != 0, "fill busy cleared early");
  set_pos(12540);
  REQUIRE((vdp_read_status() & 0x02) == 0, "fill busy not cleared");

  cur_name = "spec-3.4-copy-busy-latch-clears-after-the-last-budget";
  dma_begin(1, 1, 0);
  dma_regs(0x40, 0, 0xC0);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x00C0);
  set_pos(0);
  REQUIRE((vdp_read_status() & 0x302) == 0x202, "copy busy at 0");
  for (int64_t t = 3420; t <= 23940; t += 3420) vdp_dma_update(t, t, 224);
  set_pos(24319);
  REQUIRE((vdp_read_status() & 0x02) != 0, "copy busy cleared early");
  set_pos(24320);
  REQUIRE((vdp_read_status() & 0x02) == 0, "copy busy not cleared");
  return 0;
}

static int test_spec_7_5_h40_counter(void)
{
  static const struct { int off; unsigned h; } cases[] = {
    { 0, 0xA5 }, { 271, 0xB5 }, { 272, 0xB6 }, { 280, 0xE4 }, { 288, 0xE5 },
    { 303, 0xE5 }, { 304, 0xE6 }, { 320, 0xE6 }, { 321, 0xE7 }, { 651, 0xF7 },
    { 652, 0xF8 }, { 779, 0xFF }, { 780, 0x00 }, { 3419, 0xA4 },
  };
  char msg[128];

  cur_name = "spec-7.5-h40-counter-run-boundaries";
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    fresh();
    vdp_write_ctrl(0x8154);
    vdp_write_ctrl(0x8C01);
    line_mclk = cases[i].off;
    unsigned got = vdp_read_hv() & 0xFF;
    if (got != cases[i].h) {
      snprintf(msg, sizeof msg, "offset %d gave %02X, expected %02X",
               cases[i].off, got, cases[i].h);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_7_5_h32_counter(void)
{
  static const struct { int off; unsigned h; } cases[] = {
    { 0, 0x85 }, { 299, 0x93 }, { 300, 0xE9 }, { 759, 0xFF },
    { 760, 0x00 }, { 1000, 0x0C }, { 3419, 0x84 },
  };
  char msg[128];

  cur_name = "spec-7.5-h32-counter-run-boundaries";
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    fresh();
    vdp_write_ctrl(0x8154);
    vdp_write_ctrl(0x8C00);
    line_mclk = cases[i].off;
    unsigned got = vdp_read_hv() & 0xFF;
    if (got != cases[i].h) {
      snprintf(msg, sizeof msg, "offset %d gave %02X, expected %02X",
               cases[i].off, got, cases[i].h);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_7_5_vcounter(void)
{
  char msg[128];

  cur_name = "spec-7.5-vcounter-wrap-after-line-0xea";
  fresh();
  vdp_write_ctrl(0x8154);
  vdp_write_ctrl(0x8C00);
  static const struct { int line; unsigned v; } cases[] = {
    { 0x00, 0x00 }, { 0xEA, 0xEA }, { 0xEB, 0xE5 },
    { 0x101, 0xFB }, { 0x105, 0xFF },
  };
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    scanline = cases[i].line;
    line_mclk = 0;
    unsigned got = vdp_read_hv() >> 8;
    if (got != cases[i].v) {
      snprintf(msg, sizeof msg, "line %03X gave V %02X, expected %02X",
               cases[i].line, got, cases[i].v);
      REQUIRE(0, msg);
    }
  }
  return 0;
}

static int test_spec_7_4_hv_latch(void)
{
  cur_name = "spec-7.4-mode-4-frozen-h-and-mode-5-entry-latch";
  fresh();

  scanline = 0x40;
  line_mclk = 500;
  REQUIRE(vdp_read_hv() == 0x4000, "reset latch mode 4");
  scanline = 0x50;
  line_mclk = 900;
  REQUIRE(vdp_read_hv() == 0x5000, "mode 4 h frozen, v runs");

  vdp_write_ctrl(0x8002);
  REQUIRE(vdp_read_hv() == 0x5000, "latch bit written in mode 4");

  vdp_write_ctrl(0x8144);
  REQUIRE(vdp_read_hv() == 0x5007, "mode 5 entry latched at 5007");
  scanline = 0x60;
  line_mclk = 1500;
  REQUIRE(vdp_read_hv() == 0x5007, "mode 5 latch follows no position");

  vdp_write_ctrl(0x8000);
  REQUIRE(vdp_read_hv() == 0x6025, "latch released");
  return 0;
}

static int test_spec_4_8_68k_bus_freeze(void)
{

  cur_name = "spec-4.8-68k-to-cram-and-vram-freeze-times";
  dma_begin(1, 1, 0);
  dma_regs(8, 0x1234, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(g_cpu.cycles == 1520, "H40 active cram 8 words freeze");
  REQUIRE(vdp.addr == 16, "H40 active cram 8 words address");
  REQUIRE(dma_length_now() == 0, "H40 active cram length not cleared");
  REQUIRE(vdp.reg[21] == 0x3C && vdp.reg[22] == 0x12, "H40 active cram source");

  dma_begin(1, 1, 0);
  dma_regs(8, 0x1234, 0x7F);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  REQUIRE(g_cpu.cycles == 3040, "H40 active vram 8 words freeze");
  REQUIRE(vdp.addr == 16, "H40 active vram 8 words address");
  REQUIRE(vdp.reg[21] == 0x3C && vdp.reg[22] == 0x12, "H40 active vram source");

  dma_begin(0, 1, 0);
  dma_regs(8, 0, 0x7F);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  REQUIRE(g_cpu.cycles == 3420, "H32 active vram 8 words freeze");
  REQUIRE(vdp.reg[21] == 8 && vdp.reg[22] == 0, "H32 active vram source");

  dma_begin(1, 1, 0);
  dma_regs(18, 0x1234, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(g_cpu.cycles == 3420, "H40 active cram 18 words freeze");
  REQUIRE(vdp.addr == 36, "H40 active cram 18 words address");
  REQUIRE(vdp.reg[21] == 0x46 && vdp.reg[22] == 0x12, "H40 active cram 18 source");
  return 0;
}

static int test_spec_4_8_blank_budgets(void)
{

  cur_name = "spec-4.8-blanking-budget-and-per-line-rates";
  dma_begin(1, 1, 1);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 0x1D7C, "H40 blank vram first budget address");
  REQUIRE(g_cpu.cycles == 126540, "H40 blank vram first budget freeze");
  REQUIRE(dma_length_now() == 0x1000, "H40 blank vram length changed mid-transfer");

  dma_begin(0, 1, 1);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 0x17FE, "H32 blank vram first budget address");
  REQUIRE(g_cpu.cycles == 126540, "H32 blank vram first budget freeze");
  REQUIRE(dma_length_now() == 0x1000, "H32 blank vram length changed mid-transfer");

  dma_begin(1, 1, 1);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(g_cpu.cycles == 70749, "H40 blank cram freeze");
  REQUIRE(vdp.addr == 0x2000, "H40 blank cram address");
  REQUIRE(dma_length_now() == 0, "H40 blank cram not finished");
  REQUIRE(vdp.reg[21] == 0 && vdp.reg[22] == 0x10, "H40 blank cram source");

  dma_begin(0, 1, 1);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(g_cpu.cycles == 87008, "H32 blank cram freeze");
  REQUIRE(dma_length_now() == 0, "H32 blank cram not finished");
  return 0;
}

static int test_spec_4_8_display_off_rates(void)
{

  cur_name = "spec-4.8-display-off-one-line-budgets";
  dma_begin(1, 0, 0);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 0x18C, "H40 display off cram words");
  REQUIRE(g_cpu.cycles == 3420, "H40 display off cram freeze");

  dma_begin(1, 0, 0);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 0xCC, "H40 display off vram words");
  REQUIRE(g_cpu.cycles == 3420, "H40 display off vram freeze");

  dma_begin(0, 0, 0);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 0x142, "H32 display off cram words");
  REQUIRE(g_cpu.cycles == 3420, "H32 display off cram freeze");

  dma_begin(0, 0, 0);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 0xA6, "H32 display off vram words");
  REQUIRE(g_cpu.cycles == 3420, "H32 display off vram freeze");
  return 0;
}

static int test_spec_4_8_fill_budgets(void)
{

  cur_name = "spec-4.8-fill-first-budget-adjustment";
  dma_begin(1, 1, 0);
  dma_regs(0x1000, 0, 0x80);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.addr == 0x22, "H40 active fill first budget");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 0x46, "H40 active fill next line");

  dma_begin(0, 1, 0);
  dma_regs(0x1000, 0, 0x80);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.addr == 0x1E, "H32 active fill first budget");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 0x3E, "H32 active fill next line");

  dma_begin(1, 0, 0);
  dma_regs(0x4000, 0, 0x80);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.addr == 406, "H40 display-off fill first budget");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 814, "H40 display-off fill next line");

  dma_begin(0, 0, 0);
  dma_regs(0x4000, 0, 0x80);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.addr == 330, "H32 display-off fill first budget");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 662, "H32 display-off fill next line");
  return 0;
}

static int test_spec_4_2_blank_copy_and_h32_cram(void)
{
  cur_name = "spec-4.2-blank-copy-rates-and-h32-cram-word-rate";
  dma_begin(1, 0, 0);
  dma_regs(0x1000, 0, 0xC0);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x00C0);
  REQUIRE(vdp.addr == 204, "H40 display off copy 102 bytes");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 408, "H40 display off copy second line");

  dma_begin(0, 0, 0);
  dma_regs(0x1000, 0, 0xC0);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x00C0);
  REQUIRE(vdp.addr == 166, "H32 display off copy 83 bytes");

  dma_begin(0, 1, 0);
  dma_regs(0x1000, 0, 0x7F);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  REQUIRE(vdp.addr == 32, "H32 active cram 16 words");
  return 0;
}

static int test_spec_4_8_fill_and_copy_registers(void)
{
  cur_name = "spec-4.8-vram-fill-length-four-with-reg15-one";
  dma_begin(1, 1, 0);
  dma_regs(4, 0, 0x80);
  vdp_write_ctrl(0x8F01);
  vdp_write_ctrl(0x4100);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.vram[0x100] == 0xAB, "fill trigger word");
  for (int i = 0x101; i <= 0x104; i++)
    REQUIRE(vdp.vram[i] == 0xAB, "fill byte");
  REQUIRE(vdp.vram[0x105] == 0x00, "fill wrote past its length");
  REQUIRE(vdp.addr == 0x105, "fill final address");
  REQUIRE(dma_length_now() == 0, "fill length not cleared");
  REQUIRE(vdp.reg[21] == 4 && vdp.reg[22] == 0, "fill source advanced");

  cur_name = "spec-4.8-cram-fill-repeats-the-oldest-cleared-fifo-entry";
  dma_begin(1, 1, 0);
  dma_regs(4, 0, 0x80);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0xC000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0x0ABC);
  REQUIRE(vdp.cram[0] == 0x0AAC, "cram trigger word masked");
  for (int i = 1; i <= 4; i++)
    REQUIRE(vdp.cram[i] == 0, "cram fill repeats the cleared entry");

  cur_name = "spec-4.8-vsram-fill-repeats-the-oldest-cleared-fifo-entry";
  dma_begin(1, 1, 0);
  dma_regs(4, 0, 0x80);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0090);
  vdp_write_data(0x0ABC);
  REQUIRE(vdp.vsram[0] == 0x02BC, "vsram trigger word masked");
  for (int i = 1; i <= 4; i++)
    REQUIRE(vdp.vsram[i] == 0, "vsram fill repeats the cleared entry");

  cur_name = "spec-4.8-copy-moves-four-bytes-and-advances-the-source";
  dma_begin(1, 1, 0);
  for (int i = 0; i < 8; i++) vdp.vram[0x100 + i] = (uint8_t)(0xA0 + i);
  dma_regs(4, 0x0100, 0xC0);
  vdp_write_ctrl(0x8F01);
  vdp_write_ctrl(0x4200);
  vdp_write_ctrl(0x00C0);
  for (int i = 0; i < 4; i++)
    REQUIRE(vdp.vram[0x200 + i] == (uint8_t)(0xA0 + i), "copied byte");
  REQUIRE(vdp.addr == 0x204, "copy destination address");
  REQUIRE(vdp.reg[21] == 0x04 && vdp.reg[22] == 0x01, "copy source registers");
  REQUIRE(dma_length_now() == 0, "copy length not cleared");

  cur_name = "spec-4.8-copy-of-eight-bytes-advances-the-source-to-0108";
  dma_begin(1, 1, 0);
  for (int i = 0; i < 8; i++) vdp.vram[0x100 + i] = (uint8_t)(i + 1);
  dma_regs(8, 0x0100, 0xC0);
  vdp_write_ctrl(0x8F01);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x00C0);
  REQUIRE(vdp.reg[21] == 0x08 && vdp.reg[22] == 0x01, "copy 8 source registers");
  REQUIRE(vdp.addr == 8, "copy 8 destination address");
  return 0;
}

static int test_spec_4_8_fill_copy_busy_end_times(void)
{

  cur_name = "spec-4.8-h40-active-fill-finishes-in-twelve-byte-update";
  dma_begin(1, 1, 0);
  dma_regs(0x40, 0, 0x80);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.addr == 0x22, "fill after the trigger");
  REQUIRE(dma_length_now() == 0x40, "fill length changed mid-transfer");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 0x46, "fill after line one");
  vdp_dma_update(6840, 6840, 224);
  REQUIRE(vdp.addr == 0x6A, "fill after line two");
  vdp_dma_update(10260, 10260, 224);
  REQUIRE(vdp.addr == 0x82, "fill after the twelve-byte update");
  REQUIRE(dma_length_now() == 0, "fill length not cleared at the end");
  set_pos(12539);
  REQUIRE((vdp_read_status() & 0x02) != 0, "fill busy cleared early");
  set_pos(12540);
  REQUIRE((vdp_read_status() & 0x02) == 0, "fill busy not cleared");

  cur_name = "spec-4.8-h32-active-fill-finishes-with-two-bytes-left";
  dma_begin(0, 1, 0);
  dma_regs(0x40, 0, 0x80);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x0080);
  vdp_write_data(0xAB00);
  REQUIRE(vdp.addr == 0x1E, "H32 fill after the trigger");
  vdp_dma_update(3420, 3420, 224);
  REQUIRE(vdp.addr == 0x3E, "H32 fill after line one");
  vdp_dma_update(6840, 6840, 224);
  REQUIRE(vdp.addr == 0x5E, "H32 fill after line two");
  vdp_dma_update(10260, 10260, 224);
  REQUIRE(vdp.addr == 0x7E, "H32 fill after line three");
  vdp_dma_update(13680, 13680, 224);
  REQUIRE(vdp.addr == 0x82, "H32 fill after the two-byte update");
  REQUIRE(dma_length_now() == 0, "H32 fill length not cleared at the end");
  set_pos(14106);
  REQUIRE((vdp_read_status() & 0x02) != 0, "H32 fill busy cleared early");
  set_pos(14107);
  REQUIRE((vdp_read_status() & 0x02) == 0, "H32 fill busy not cleared");

  cur_name = "spec-4.8-h40-active-copy-finishes-with-one-byte-left";
  dma_begin(1, 1, 0);
  dma_regs(0x40, 0, 0xC0);
  vdp_write_ctrl(0x8F02);
  vdp_write_ctrl(0x4000);
  vdp_write_ctrl(0x00C0);
  REQUIRE(vdp.addr == 18, "copy after the arming call");
  REQUIRE(dma_length_now() == 0x40, "copy length changed mid-transfer");
  for (int64_t t = 3420; t <= 20520; t += 3420) vdp_dma_update(t, t, 224);
  REQUIRE(vdp.addr == 126, "copy after six updates");
  vdp_dma_update(23940, 23940, 224);
  REQUIRE(vdp.addr == 128, "copy after the one-byte update");
  REQUIRE(dma_length_now() == 0, "copy length not cleared at the end");
  set_pos(24319);
  REQUIRE((vdp_read_status() & 0x02) != 0, "copy busy cleared early");
  set_pos(24320);
  REQUIRE((vdp_read_status() & 0x02) == 0, "copy busy not cleared");
  return 0;
}

int main(void)
{
  struct test { const char *name; int (*fn)(void); };
  struct test tests[] = {
    { "reg-write-stores-value-and-ignores-index-above-23", test_register_write },
    { "vram-word-write-stores-big-endian-and-advances-by-reg15", test_vram_write },
    { "vram-odd-address-writes-the-word-byte-swapped", test_vram_odd },
    { "cram-write-masks-0eee-and-wraps-at-64-entries", test_cram_write },
    { "vsram-write-masks-07ff-and-ignores-addresses-above-79", test_vsram_write },
    { "status-read-and-data-write-cancel-a-pending-command", test_command_latch },
    { "vram-read-returns-big-endian-words-in-order", test_vram_read },
    { "dma-fill-writes-the-high-byte-from-the-post-write-address", test_dma_fill },
    { "dma-fill-transfers-one-blanking-budget-per-update-and-clears-registers-at-the-end",
      test_dma_fill_spreads },
    { "fifo-schedules-vram-words-in-the-measured-h40-access-slots", test_fifo_slots },
    { "dma-68k-to-vram-copies-ram-words-and-charges-cpu-time", test_dma_68k_to_vram },
    { "dma-68k-to-cram-masks-each-word-to-0eee", test_dma_68k_to_cram },
    { "dma-copy-moves-vram-bytes-from-the-source-registers", test_dma_copy },
    { "status-read-vblank-latch-fifo-empty-and-clear-on-read", test_status },
    { "irq-level-follows-pending-flags-enables-and-ack-order", test_irq },
    { "hv-h40-h32-counter-mapping-and-ntsc-vcounter-wrap", test_hv },
    { "spec-2.7-single-write-completion-slots", test_spec_2_7_single_writes },
    { "spec-2.7-burst-completions-full-and-empty-bits", test_spec_2_7_bursts_and_stall },
    { "spec-2.7-cram-single-slot-and-h32-wrap-sequences", test_spec_2_7_cram_and_h32_sequences },
    { "spec-2.7-second-write-uses-the-first-free-slot-after-the-newest", test_spec_2_7_spaced_writes },
    { "spec-2.6-vblank-and-display-off-writes-take-no-slot-time",
      test_spec_2_6_blanking_and_display_off },
    { "spec-3.4-hblank-bit-window-edges", test_spec_3_4_hblank_windows },
    { "spec-3.4-vblank-latch-and-display-off-force", test_spec_3_4_vblank_and_display_off },
    { "spec-3.4-latched-bits-and-status-mask", test_spec_3_4_latched_bits },
    { "spec-3.4-fifo-bits-and-busy-latch", test_spec_3_4_fifo_bits_and_busy },
    { "spec-7.5-h40-counter-run-boundaries", test_spec_7_5_h40_counter },
    { "spec-7.5-h32-counter-run-boundaries", test_spec_7_5_h32_counter },
    { "spec-7.5-vcounter-wrap", test_spec_7_5_vcounter },
    { "spec-7.4-hv-latch", test_spec_7_4_hv_latch },
    { "spec-4.8-68k-bus-freeze", test_spec_4_8_68k_bus_freeze },
    { "spec-4.8-blank-budgets", test_spec_4_8_blank_budgets },
    { "spec-4.8-display-off-rates", test_spec_4_8_display_off_rates },
    { "spec-4.2-blank-copy-rates-and-h32-cram-word-rate",
      test_spec_4_2_blank_copy_and_h32_cram },
    { "spec-4.8-fill-budgets", test_spec_4_8_fill_budgets },
    { "spec-4.8-fill-and-copy-registers", test_spec_4_8_fill_and_copy_registers },
    { "spec-4.8-fill-copy-busy-end-times", test_spec_4_8_fill_copy_busy_end_times },
  };

  for (unsigned i = 0; i < sizeof tests / sizeof tests[0]; i++) {
    cur_name = tests[i].name;
    if (tests[i].fn() == 0) printf("ok %s\n", tests[i].name);
    else failures++;
  }

  if (failures) {
    printf("FAIL: check-platform-vdp-io %d failed\n", failures);
    return 1;
  }
  printf("PASS: check-platform-vdp-io\n");
  return 0;
}
