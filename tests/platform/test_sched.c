#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "movie.h"
#include "run.h"
#include "sound.h"
#include "vdp.h"

#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

struct vdp vdp;

static const char *cur_name;
static int failures;

#define VEC4_HANDLER 0x000400
#define VEC6_HANDLER 0x000600
#define ENTRY_LOG 512

static int rendered[1024];
static unsigned rendered_n;

void vdp_reset(void)
{
  memset(&vdp, 0, sizeof vdp);
  rendered_n = 0;
}

void vdp_render_line(int line)
{
  if (rendered_n < sizeof rendered / sizeof rendered[0]) rendered[rendered_n] = line;
  rendered_n++;
}

int vdp_irq_level(void)
{
  if (vdp.vint_pending && (vdp.reg[1] & 0x20)) return 6;
  if (vdp.hint_pending && (vdp.reg[0] & 0x10)) return 4;
  return 0;
}

void vdp_irq_ack(int level)
{
  (void)level;
  if ((vdp.reg[1] & 0x20) && vdp.vint_pending) {
    vdp.vint_pending = 0;
    vdp.status &= (uint16_t)~0x80;
  } else {
    vdp.hint_pending = 0;
  }
}

int vdp_display_width(void)
{
  return 320;
}

static int data_reads, data_writes, ctrl_writes, status_reads, hv_reads;
static uint16_t last_data_w, last_ctrl_w;

static struct dma_call { int64_t cycles, line_start; int frame_h; } dma_calls[4096];
static unsigned dma_call_n;

void vdp_dma_update(int64_t cycles, int64_t line_start, int frame_h)
{
  if (dma_call_n < sizeof dma_calls / sizeof dma_calls[0]) {
    dma_calls[dma_call_n].cycles = cycles;
    dma_calls[dma_call_n].line_start = line_start;
    dma_calls[dma_call_n].frame_h = frame_h;
  }
  dma_call_n++;
}

uint16_t vdp_read_data(void) { data_reads++; return 0; }
void vdp_write_data(uint16_t value) { last_data_w = value; data_writes++; }
uint16_t vdp_read_status(void) { status_reads++; return vdp.status; }
void vdp_write_ctrl(uint16_t value) { last_ctrl_w = value; ctrl_writes++; }
uint16_t vdp_read_hv(void) { hv_reads++; return 0; }

struct entry {
  int64_t cycles;
  int line, mclk;
  unsigned frame;
};

static struct entry irq4_log[ENTRY_LOG], irq6_log[ENTRY_LOG];
static unsigned irq4_n, irq6_n;

static void record_entry(struct entry *log, unsigned *n, const struct cpu *c)
{
  if (*n < ENTRY_LOG) {
    log[*n].cycles = c->cycles;
    log[*n].line = hw_scanline();
    log[*n].mclk = hw_line_mclk();
    log[*n].frame = hw_frame;
  }
  (*n)++;
}

static void exception_return(struct cpu *c)
{
  m68k_set_sr(c, rd16(c->a[7]));
  c->a[7] += 2;
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
}

static void f_irq4(struct cpu *c)
{
  record_entry(irq4_log, &irq4_n, c);
  exception_return(c);
}

static void f_irq6(struct cpu *c)
{
  record_entry(irq6_log, &irq6_n, c);
  exception_return(c);
}

const struct m68k_func m68k_functab[] = {
  { VEC4_HANDLER, f_irq4 },
  { VEC6_HANDLER, f_irq6 },
};
const unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];

static int observing;
static int last_line = -1;
static int line_seq[1024];
static unsigned line_seq_n;
static long obs_set, obs_clear, status_mismatch;

static void observe(void)
{
  int line = hw_scanline();

  if (line != last_line) {
    if (line_seq_n < sizeof line_seq / sizeof line_seq[0]) line_seq[line_seq_n] = line;
    line_seq_n++;
    last_line = line;
  }

  int expect_vblank = line >= 224 && line < 261;
  if (vdp.status & 0x08) obs_set++;
  else obs_clear++;
  if (((vdp.status & 0x08) != 0) != expect_vblank) status_mismatch++;
}

static void put32(uint8_t *p, uint32_t value)
{
  p[0] = (uint8_t)(value >> 24);
  p[1] = (uint8_t)(value >> 16);
  p[2] = (uint8_t)(value >> 8);
  p[3] = (uint8_t)value;
}

static void setup_run(void)
{
  memset(&g_cpu, 0, sizeof g_cpu);
  g_cpu.a[7] = 0xFFFFFE00;
  m68k_set_sr(&g_cpu, 0x2300);
  memset(rom, 0, 0x1000);
  rom_size = 0x1000;
  put32(rom + 0x70, VEC4_HANDLER);
  put32(rom + 0x78, VEC6_HANDLER);
  irq4_n = 0;
  irq6_n = 0;
  observing = 0;
  last_line = -1;
  line_seq_n = 0;
  obs_set = obs_clear = status_mismatch = 0;
  dma_call_n = 0;
  hw_reset();
}

static int cpu_sync(void)
{
  if (g_cpu.cycles >= g_cpu.cycle_end) m68k_sync(&g_cpu, 0x1000);
  return 0;
}

static int run_frames(unsigned frames)
{
  unsigned start = hw_frame;
  for (;;) {
    cpu_sync();
    if (hw_frame >= start + frames) return 0;
    if (observing) observe();
    g_cpu.cycles += 56;
    if (g_cpu.cycles > 4000000000LL) return 1;
  }
}

static int write_zeros(const char *path, size_t size)
{
  FILE *f = fopen(path, "wb");
  if (!f) return 0;
  for (size_t i = 0; i < size; i++) fputc(0, f);
  fclose(f);
  return 1;
}

static long file_size(const char *path)
{
  struct stat st;
  return stat(path, &st) == 0 ? (long)st.st_size : -1;
}

static int count_lines(const char *path)
{
  FILE *f = fopen(path, "r");
  if (!f) return -1;
  int lines = 0, last = '\n', c;
  while ((c = fgetc(f)) != EOF) {
    if (c == '\n') lines++;
    last = c;
  }
  if (last != '\n') lines++;
  fclose(f);
  return lines;
}

static int test_render_order(void)
{
  setup_run();
  if (run_frames(3)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  char msg[160];
  if (rendered_n != 3 * 224) {
    snprintf(msg, sizeof msg, "rendered %u lines, expected %u", rendered_n, 3 * 224);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  for (unsigned frame = 0; frame < 3; frame++)
    for (int line = 0; line < 224; line++) {
      unsigned i = frame * 224 + (unsigned)line;
      if (rendered[i] != line) {
        snprintf(msg, sizeof msg, "frame %u call %u rendered line %d, expected %d",
                 frame, i - frame * 224, rendered[i], line);
        printf("NOT OK %s: %s\n", cur_name, msg);
        return 1;
      }
    }
  return 0;
}

static int test_scanline_order(void)
{
  setup_run();
  if (run_frames(1)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  observing = 1;
  last_line = -1;
  line_seq_n = 0;
  if (run_frames(2)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  observing = 0;

  char msg[160];
  if (line_seq_n < 262) {
    snprintf(msg, sizeof msg, "observed %u distinct scanlines, expected 262", line_seq_n);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  for (unsigned i = 0; i < 262; i++) {
    int expect = (int)((i + 224) % 262);
    if (line_seq[i] != expect) {
      snprintf(msg, sizeof msg, "scanline %u was %d, expected %d", i, line_seq[i], expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  return 0;
}

static int test_dma_update_points(void)
{
  setup_run();
  vdp.reg[1] = 0x64;
  if (run_frames(2)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }

  char msg[180];
  unsigned expect_calls = 2 * (1 + 1 + 224);
  if (dma_call_n != expect_calls + 1) {
    snprintf(msg, sizeof msg, "%u dma updates over 2 frames, expected %u plus the next start",
             dma_call_n, expect_calls);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  unsigned i = 0;
  for (unsigned frame = 0; frame < 2; frame++) {
    if (dma_calls[i].cycles != 0 || dma_calls[i].line_start != 0) {
      snprintf(msg, sizeof msg, "frame %u start update at %lld/%lld, expected 0/0",
               frame, (long long)dma_calls[i].cycles, (long long)dma_calls[i].line_start);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    i++;
    int64_t last_line = (int64_t)37 * 3420;
    if (dma_calls[i].cycles != last_line || dma_calls[i].line_start != last_line) {
      snprintf(msg, sizeof msg, "frame %u line 261 update at %lld/%lld, expected %lld",
               frame, (long long)dma_calls[i].cycles, (long long)dma_calls[i].line_start,
               (long long)last_line);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    i++;
    for (int line = 0; line < 224; line++) {
      int64_t start = (int64_t)(38 + line) * 3420;
      if (dma_calls[i].cycles != start || dma_calls[i].line_start != start) {
        snprintf(msg, sizeof msg, "frame %u line %d update at %lld/%lld, expected %lld",
                 frame, line, (long long)dma_calls[i].cycles,
                 (long long)dma_calls[i].line_start, (long long)start);
        printf("NOT OK %s: %s\n", cur_name, msg);
        return 1;
      }
      i++;
    }
  }
  if (dma_calls[i].cycles != 0 || dma_calls[i].line_start != 0) {
    snprintf(msg, sizeof msg, "next frame start update at %lld/%lld, expected 0/0",
             (long long)dma_calls[i].cycles, (long long)dma_calls[i].line_start);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_vint(void)
{
  setup_run();
  vdp.reg[1] = 0x64;
  if (run_frames(3)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }

  char msg[160];
  if (irq6_n != 2) {
    snprintf(msg, sizeof msg, "level 6 ran %u times over 3 frames, expected 2 "
                              "(the first frame after reset suppresses VINT)", irq6_n);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  for (unsigned i = 0; i < irq6_n && i < ENTRY_LOG; i++) {
    if (irq6_log[i].frame != i + 1) {
      snprintf(msg, sizeof msg, "level 6 run %u happened in frame %u, expected %u",
               i, irq6_log[i].frame, i + 1);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    if (irq6_log[i].line != 224) {
      snprintf(msg, sizeof msg, "level 6 run %u entered on line %d, expected 224",
               i, irq6_log[i].line);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    int latest = 788 + 56 + 59 * 7 + 14;
    if (irq6_log[i].mclk < 788 || irq6_log[i].mclk > latest) {
      snprintf(msg, sizeof msg, "level 6 run %u entered at mclk %d, expected 788..%d",
               i, irq6_log[i].mclk, latest);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  return 0;
}

static int test_hint(void)
{
  setup_run();
  vdp.reg[0] = 0x14;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 0x0F;
  vdp.hint_counter = vdp.reg[10];
  if (run_frames(4)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }

  char msg[200];
  static const int expect_lines[14] = { 15, 31, 47, 63, 79, 95, 111, 127,
                                        143, 159, 175, 191, 207, 223 };
  unsigned per_frame[4] = { 0, 0, 0, 0 };
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++)
    if (irq4_log[i].frame < 4) per_frame[irq4_log[i].frame]++;

  /* Frame 0 catches the reset phase up in one hw_sync, so the CPU never runs on
     the lines before the reset position and those interrupts collapse into one. */
  for (unsigned frame = 1; frame < 4; frame++) {
    if (per_frame[frame] != 14) {
      snprintf(msg, sizeof msg, "frame %u raised the line interrupt %u times, expected 14",
               frame, per_frame[frame]);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  unsigned seen = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++) {
    if (irq4_log[i].frame == 0) continue;
    int expect = expect_lines[seen % 14];
    seen++;
    if (irq4_log[i].line != expect) {
      snprintf(msg, sizeof msg, "line interrupt %u entered on line %d, expected %d",
               i, irq4_log[i].line, expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  return 0;
}

static int test_vblank_status(void)
{
  setup_run();
  observing = 1;
  if (run_frames(3)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  observing = 0;

  char msg[160];
  if (status_mismatch) {
    snprintf(msg, sizeof msg, "VBLANK latch disagreed with the scanline %ld times", status_mismatch);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (!obs_set || !obs_clear) {
    snprintf(msg, sizeof msg, "saw %ld vblank and %ld non-vblank samples", obs_set, obs_clear);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_bus_refresh(void)
{
  setup_run();
  vdp.reg[0] = 0x00;
  vdp.reg[1] = 0x00;
  vdp.reg[10] = 0x00;
  vdp.hint_counter = 0;

  while (hw_frame < 1) {
    cpu_sync();
    if (hw_frame >= 1) break;
    g_cpu.cycles += 56;
  }

  unsigned start = hw_frame;
  long long consumed = 0, iterations = 0;
  while (hw_frame == start) {
    cpu_sync();
    if (hw_frame != start) break;
    g_cpu.cycles += 56;
    consumed += 56;
    if (++iterations > 10000000) {
      printf("NOT OK %s: no frame end\n", cur_name);
      return 1;
    }
  }

  double frame = 262.0 * 3420.0;
  double refresh = 14.0 * (frame / (128.0 * 7 + 14));
  double shortfall = frame - (double)consumed;
  char msg[200];
  if (shortfall < refresh * 0.98 || shortfall > refresh * 1.02) {
    snprintf(msg, sizeof msg, "loop consumed %lld mclk, frame %f, shortfall %f, expected %f",
             consumed, frame, shortfall, refresh);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_refresh_after_hw_sync(void)
{
  setup_run();
  int64_t due = g_cpu.refresh_deadline;
  g_cpu.cycles = due;
  hw_sync(&g_cpu);
  if (g_cpu.cycles != due || g_cpu.refresh_deadline != due) {
    printf("NOT OK %s: hw_sync charged the refresh (cycles %lld deadline %lld)\n", cur_name,
           (long long)g_cpu.cycles, (long long)g_cpu.refresh_deadline);
    return 1;
  }
  if (g_cpu.cycle_end > due) {
    printf("NOT OK %s: cycle_end %lld is past the due refresh %lld\n", cur_name,
           (long long)g_cpu.cycle_end, (long long)due);
    return 1;
  }
  if (m68k_sync(&g_cpu, 0x1000) != 0) {
    printf("NOT OK %s: sync reported unwound\n", cur_name);
    return 1;
  }
  if (g_cpu.cycles != due + 14 || g_cpu.refresh_deadline != due + 896) {
    printf("NOT OK %s: m68k_sync left cycles %lld deadline %lld\n", cur_name,
           (long long)g_cpu.cycles, (long long)g_cpu.refresh_deadline);
    return 1;
  }
  return 0;
}

static int test_reset_phase(void)
{
  char msg[200];
  setup_run();
  /* Hard reset puts the first instruction 229 lines and 1004 master clocks into
     the frame, plus the 40-cycle reset exception, rounded down to an instruction
     boundary: the recorded runs show the first HV counter value as 0x9F. */
  if (g_cpu.cycles != 784462) {
    snprintf(msg, sizeof msg, "resumed at mclk %lld, expected 784462",
             (long long)g_cpu.cycles);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  cpu_sync();
  if (hw_scanline() != 191 || hw_line_mclk() != 1282) {
    snprintf(msg, sizeof msg, "first sync at line %d mclk %d, expected 191/1282",
             hw_scanline(), hw_line_mclk());
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (hw_frame != 0) {
    snprintf(msg, sizeof msg, "first sync already counted frame %u", hw_frame);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_frame_end(void)
{
  const char *rom_path = "build/tests/sched_rom.bin";
  char msg[200];
  if (!write_zeros(rom_path, 0x1000)) {
    printf("NOT OK %s: cannot write %s\n", cur_name, rom_path);
    return 1;
  }

  fflush(NULL);
  pid_t pid = fork();
  if (pid < 0) {
    printf("NOT OK %s: fork failed\n", cur_name);
    return 1;
  }
  if (pid == 0) {
    char *argv[] = { (char *)"test_sched",
                     (char *)"--rom", (char *)rom_path,
                     (char *)"--out", (char *)"build/tests/sched_run",
                     (char *)"--frames", (char *)"3",
                     (char *)"--frame-every", (char *)"1",
                     (char *)"--state-every", (char *)"1", NULL };
    struct run_options o;
    memset(&g_cpu, 0, sizeof g_cpu);
    g_cpu.a[7] = 0xFFFFFE00;
    m68k_set_sr(&g_cpu, 0x2300);
    if (!run_parse_args(11, argv, &o)) _exit(5);
    if (!run_begin(&o)) _exit(6);
    for (long i = 0; i < 20000000L; i++) {
      if (g_cpu.cycles >= g_cpu.cycle_end) m68k_sync(&g_cpu, 0x1000);
      g_cpu.cycles += 56;
    }
    _exit(7);
  }

  int status = 0;
  waitpid(pid, &status, 0);
  if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
    snprintf(msg, sizeof msg, "child exited with status %d", WIFEXITED(status) ? WEXITSTATUS(status) : -1);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  int lines = count_lines("build/tests/sched_run/hashes.txt");
  if (lines != 4) {
    snprintf(msg, sizeof msg, "hashes.txt has %d lines, expected 4", lines);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  long ppm = file_size("build/tests/sched_run/frames/000002.ppm");
  if (ppm != 15 + 320 * 224 * 3) {
    snprintf(msg, sizeof msg, "000002.ppm is %ld bytes, expected %d", ppm, 15 + 320 * 224 * 3);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  long state = file_size("build/tests/sched_run/state/000002.bin");
  if (state != 131376) {
    snprintf(msg, sizeof msg, "000002.bin is %ld bytes, expected 131376", state);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int pad_case(unsigned buttons, uint8_t expect_hi, uint8_t expect_lo, char *msg, size_t n)
{
  io_reset();
  wr8(0xA10009, 0x40);
  io_set_pad(0, buttons);
  wr8(0xA10003, 0x40);
  uint8_t hi = rd8(0xA10003);
  wr8(0xA10003, 0x00);
  uint8_t lo = rd8(0xA10003);
  if (hi != expect_hi) {
    snprintf(msg, n, "TH=1 read %02X, expected %02X", hi, expect_hi);
    return 0;
  }
  if (lo != expect_lo) {
    snprintf(msg, n, "TH=0 read %02X, expected %02X", lo, expect_lo);
    return 0;
  }
  return 1;
}

static int test_pad(void)
{
  char msg[200];

  if (!pad_case(PAD_START | PAD_A | PAD_UP, 0x7E, 0x02, msg, sizeof msg)
      || !pad_case(PAD_B | PAD_C | PAD_LEFT, 0x4B, 0x33, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  io_reset();
  wr8(0xA10009, 0x40);
  io_set_pad(0, PAD_UP);
  wr8(0xA10003, 0x40);
  uint8_t up = rd8(0xA10003);
  if (up != 0x7E) {
    snprintf(msg, sizeof msg, "single UP with TH=1 read %02X, expected 7E", up);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  if (rd8(0xA10001) != 0xA0) {
    snprintf(msg, sizeof msg, "version register reads %02X, expected A0", rd8(0xA10001));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd16(0xA10000) != 0xA0A0) {
    snprintf(msg, sizeof msg, "version word reads %04X, expected A0A0", rd16(0xA10000));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  data_writes = ctrl_writes = status_reads = hv_reads = 0;
  wr16(0xC00000, 0x1234);
  if (data_writes != 1 || last_data_w != 0x1234) {
    snprintf(msg, sizeof msg, "0xC00000 wrote %u times, last %04X", data_writes, last_data_w);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xC00002, 0x56);
  if (data_writes != 2 || last_data_w != 0x5656) {
    snprintf(msg, sizeof msg, "byte write to 0xC00002 produced %04X", last_data_w);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr16(0xC80000, 0x9ABC);
  if (data_writes != 3 || last_data_w != 0x9ABC) {
    snprintf(msg, sizeof msg, "mirrored 0xC80000 produced %04X", last_data_w);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr16(0xC00004, 0x8004);
  wr8(0xC00007, 0x0A);
  if (ctrl_writes != 2 || last_ctrl_w != 0x0A0A) {
    snprintf(msg, sizeof msg, "control port writes %u, last %04X", ctrl_writes, last_ctrl_w);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  vdp.status = 0x3FF;
  if (rd16(0xC00004) != 0x3FF) {
    snprintf(msg, sizeof msg, "0xC00004 read %04X, expected 03FF", rd16(0xC00004));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd8(0xC00005) != 0xFF) {
    snprintf(msg, sizeof msg, "0xC00005 read %02X, expected FF", rd8(0xC00005));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd16(0xC00008) != 0x0000 || hv_reads != 1) {
    snprintf(msg, sizeof msg, "0xC00008 read %04X with %d hv reads", rd16(0xC00008), hv_reads);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  int writes_before = data_writes + ctrl_writes;
  wr8(0xC00011, 0x40);
  wr8(0xC00020, 0x40);
  if (data_writes + ctrl_writes != writes_before) {
    snprintf(msg, sizeof msg, "PSG or invalid VDP write reached a port");
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_z80_bus(void)
{
  char msg[200];

  io_reset();
  if (rd8(0xA11100) != 0x01) {
    snprintf(msg, sizeof msg, "0xA11100 after reset reads %02X, expected 01", rd8(0xA11100));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr16(0xA11100, 0x0100);
  wr16(0xA11200, 0x0100);
  if ((rd8(0xA11100) & 0x01) != 0) {
    snprintf(msg, sizeof msg, "0xA11100 reads %02X after the request, expected bit 0 clear",
             rd8(0xA11100));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA00010, 0x5A);
  if (rd8(0xA00010) != 0x5A) {
    snprintf(msg, sizeof msg, "z80 ram reads %02X, expected 5A", rd8(0xA00010));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd8(0xA02010) != 0x5A) {
    snprintf(msg, sizeof msg, "z80 ram mirror reads %02X, expected 5A", rd8(0xA02010));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  /* Releasing the bus starts the Z80, which traps on RAM that is neither the
     driver nor the boot leftovers (z80-start-on-a-foreign-image-traps), so
     the RAM goes back to the cleared state first. */
  wr8(0xA00010, 0x00);
  wr16(0xA11100, 0x0000);
  if (rd8(0xA00010) != 0xFF) {
    snprintf(msg, sizeof msg, "z80 area reads %02X after releasing the bus, expected FF",
             rd8(0xA00010));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_io_registers(void)
{
  static const uint8_t expect[16] = {
    0xA0, 0x7F, 0x7F, 0x7F, 0x00, 0x00, 0x00, 0xFF,
    0x00, 0x00, 0xFF, 0x00, 0x00, 0xFB, 0x00, 0x00,
  };
  char msg[200];

  io_reset();
  for (unsigned off = 0; off < 16; off++) {
    uint32_t addr = 0xA10001 + 2 * off;
    uint8_t odd = rd8(addr);
    if (odd != expect[off]) {
      snprintf(msg, sizeof msg, "register %X at %06X reads %02X after reset, expected %02X",
               off, addr, odd, expect[off]);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    if (rd8(addr - 1) != odd) {
      snprintf(msg, sizeof msg, "register %X even byte reads %02X, odd byte reads %02X",
               off, rd8(addr - 1), odd);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  if (rd16(0xA1000C) != 0x0000) {
    snprintf(msg, sizeof msg, "word read of 0xA1000C is %04X, expected 0000", rd16(0xA1000C));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10001, 0x12);
  if (rd8(0xA10001) != 0xA0) {
    snprintf(msg, sizeof msg, "version register changed to %02X after a write", rd8(0xA10001));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_io_control_registers(void)
{
  static const uint32_t ctrl_addr[3] = { 0xA10009, 0xA1000B, 0xA1000D };
  char msg[200];

  io_reset();
  for (unsigned port = 0; port < 3; port++) {
    wr8(ctrl_addr[port], 0x40);
    if (rd8(ctrl_addr[port]) != 0x40) {
      snprintf(msg, sizeof msg, "port %u control reads %02X after writing 40",
               port, rd8(ctrl_addr[port]));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    wr8(ctrl_addr[port], 0x7A);
    if (rd8(ctrl_addr[port]) != 0x7A) {
      snprintf(msg, sizeof msg, "port %u control reads %02X after writing 7A",
               port, rd8(ctrl_addr[port]));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }

  io_reset();
  wr8(0xA10008, 0x40);
  if (rd8(0xA10009) != 0x00) {
    snprintf(msg, sizeof msg, "even byte write 0xA10008 set port A control to %02X",
             rd8(0xA10009));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  io_reset();
  wr8(0xA10009, 0x40);
  wr16(0xA10002, 0x40FF);
  if (rd8(0xA10003) != 0xFF) {
    snprintf(msg, sizeof msg, "word write 0xA10002=40FF left port A data reading %02X, expected FF",
             rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_io_serial_registers(void)
{
  static const uint32_t tx_addr[3] = { 0xA1000F, 0xA10015, 0xA1001B };
  static const uint32_t rx_addr[3] = { 0xA10011, 0xA10017, 0xA1001D };
  static const uint32_t sctrl_addr[3] = { 0xA10013, 0xA10019, 0xA1001F };
  char msg[200];

  io_reset();
  for (unsigned port = 0; port < 3; port++) {
    wr8(tx_addr[port], 0x5A);
    if (rd8(tx_addr[port]) != 0x5A) {
      snprintf(msg, sizeof msg, "port %u TxData reads %02X after writing 5A",
               port, rd8(tx_addr[port]));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    wr8(rx_addr[port], 0xA5);
    if (rd8(rx_addr[port]) != 0x00) {
      snprintf(msg, sizeof msg, "port %u RxData reads %02X after writing A5",
               port, rd8(rx_addr[port]));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    wr8(sctrl_addr[port], 0xFF);
    if (rd8(sctrl_addr[port]) != 0xF8) {
      snprintf(msg, sizeof msg, "port %u SCtrl reads %02X after writing FF",
               port, rd8(sctrl_addr[port]));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  return 0;
}

static int test_io_boot_probes(void)
{
  char msg[200];

  io_reset();
  if (rd16(0xA1000C) != 0x0000) {
    snprintf(msg, sizeof msg, "tst.w $A1000C reads %04X, expected 0000", rd16(0xA1000C));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd8(0xA1000D) & 0x40) {
    snprintf(msg, sizeof msg, "btst #6,$A1000D reads %02X, expected bit 6 clear", rd8(0xA1000D));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

/* run_end shuts the sound subsystem down like the game's exit does; the tests
   after this one still reset the platform, which needs it. */
static void end_run_keep_sound(void)
{
  run_end();
  sound_init(rom, ROM_MAX);
}

static int test_movie(void)
{
  const char *movie_path = "build/tests/sched_movie.txt";
  const char *rom_path = "build/tests/sched_rom.bin";
  char msg[200];

  FILE *f = fopen(movie_path, "w");
  if (!f) {
    printf("NOT OK %s: cannot write %s\n", cur_name, movie_path);
    return 1;
  }
  fprintf(f, "0 .\n1 S\n2 .\n");
  fclose(f);

  char *argv[] = { (char *)"test_sched", (char *)"--rom", (char *)rom_path,
                   (char *)"--movie", (char *)movie_path, NULL };
  struct run_options o;
  if (!run_parse_args(5, argv, &o)) {
    printf("NOT OK %s: argument parsing failed\n", cur_name);
    return 1;
  }
  if (!run_begin(&o)) {
    printf("NOT OK %s: run_begin failed\n", cur_name);
    return 1;
  }

  static const unsigned expect[3] = { 0, PAD_START, 0 };
  for (unsigned frame = 0; frame < 3; frame++) {
    hw_frame = frame;
    unsigned got = run_pad(0);
    if (got != expect[frame]) {
      snprintf(msg, sizeof msg, "frame %u pad is %02X, expected %02X", frame, got, expect[frame]);
      printf("NOT OK %s: %s\n", cur_name, msg);
      end_run_keep_sound();
      return 1;
    }
  }
  end_run_keep_sound();
  return 0;
}

static int test_spec_6_6_reset_values(void)
{
  static const uint8_t expect[16] = {
    0xA0, 0x7F, 0x7F, 0x7F, 0x00, 0x00, 0x00, 0xFF,
    0x00, 0x00, 0xFF, 0x00, 0x00, 0xFB, 0x00, 0x00,
  };
  char msg[200];

  io_reset();
  for (unsigned off = 0; off < 16; off++) {
    if (rd8(0xA10001 + 2 * off) != expect[off]) {
      snprintf(msg, sizeof msg, "register %X odd read %02X, expected %02X",
               off, rd8(0xA10001 + 2 * off), expect[off]);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    if (rd8(0xA10000 + 2 * off) != expect[off]) {
      snprintf(msg, sizeof msg, "register %X even read %02X, expected %02X",
               off, rd8(0xA10000 + 2 * off), expect[off]);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  if (rd16(0xA10000) != 0xA0A0) {
    snprintf(msg, sizeof msg, "version word reads %04X, expected A0A0", rd16(0xA10000));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10001, 0x12);
  if (rd8(0xA10001) != 0xA0) {
    snprintf(msg, sizeof msg, "version register changed to %02X", rd8(0xA10001));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_5_reset_state(void)
{
  char msg[200];

  io_reset();
  wr16(0xA11100, 0x0100);
  wr16(0xA11200, 0x0100);
  wr8(0xA00010, 0x5A);
  io_set_pad(0, PAD_START);

  io_reset();
  if (rd8(0xA11100) != 0x01) {
    snprintf(msg, sizeof msg, "ZBUSREQ after reset reads %02X, expected 01", rd8(0xA11100));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd8(0xA00010) != 0xFF) {
    snprintf(msg, sizeof msg, "z80 area after reset reads %02X, expected FF", rd8(0xA00010));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr16(0xA11100, 0x0100);
  wr16(0xA11200, 0x0100);
  if (rd8(0xA00010) != 0x00) {
    snprintf(msg, sizeof msg, "z80 ram after reset reads %02X, expected 00", rd8(0xA00010));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10009, 0x40);
  wr8(0xA10003, 0x40);
  if (rd8(0xA10003) != 0x7F) {
    snprintf(msg, sizeof msg, "pad snapshot after reset reads %02X, expected 7F",
             rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_2_read_only_and_serial_registers(void)
{
  char msg[200];

  io_reset();
  wr8(0xA10011, 0x5A);
  if (rd8(0xA10011) != 0x00) {
    snprintf(msg, sizeof msg, "RxData reads %02X after a write, expected 00", rd8(0xA10011));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA1000F, 0x5A);
  if (rd8(0xA1000F) != 0x5A) {
    snprintf(msg, sizeof msg, "TxData reads %02X after writing 5A", rd8(0xA1000F));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10013, 0x5A);
  if (rd8(0xA10013) != 0x58) {
    snprintf(msg, sizeof msg, "SCtrl reads %02X after writing 5A, expected 58", rd8(0xA10013));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10013, 0xA5);
  if (rd8(0xA10013) != 0xA0) {
    snprintf(msg, sizeof msg, "SCtrl reads %02X after writing A5, expected A0", rd8(0xA10013));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_2_word_read_of_control_and_boot_probe(void)
{
  char msg[200];

  io_reset();
  if (rd16(0xA1000C) != 0x0000) {
    snprintf(msg, sizeof msg, "word read of 0xA1000C is %04X, expected 0000", rd16(0xA1000C));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (rd8(0xA1000D) & 0x40) {
    snprintf(msg, sizeof msg, "0xA1000D reads %02X, expected bit 6 clear", rd8(0xA1000D));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr16(0xA1000C, 0x4040);
  if (rd16(0xA1000C) != 0x4040) {
    snprintf(msg, sizeof msg, "port C control word write reads %04X", rd16(0xA1000C));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_3_pad_truth_table(void)
{
  char msg[200];

  if (!pad_case(PAD_UP, 0x7E, 0x32, msg, sizeof msg)
      || !pad_case(PAD_A, 0x7F, 0x23, msg, sizeof msg)
      || !pad_case(PAD_UP | PAD_A | PAD_B | PAD_C, 0x4E, 0x22, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_3_pad_th_input(void)
{
  char msg[200];

  if (!pad_case(0, 0x7F, 0x33, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  io_reset();
  wr8(0xA10003, 0x00);
  if (rd8(0xA10003) != 0x7F) {
    snprintf(msg, sizeof msg, "TH input with control 0 reads %02X, expected 7F",
             rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10003, 0x40);
  if (rd8(0xA10003) != 0x7F) {
    snprintf(msg, sizeof msg, "TH input with data bit 6 reads %02X, expected 7F",
             rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_3_pad_mask_rule(void)
{
  char msg[200];

  io_reset();
  wr8(0xA10003, 0x5A);
  if (rd8(0xA10003) != 0x7F) {
    snprintf(msg, sizeof msg, "data 5A reads %02X, expected 7F", rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA10003, 0xA5);
  if (rd8(0xA10003) != 0xFF) {
    snprintf(msg, sizeof msg, "data A5 reads %02X, expected FF", rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  io_reset();
  wr8(0xA10009, 0x0F);
  wr8(0xA10003, 0xF0);
  if (rd8(0xA10003) != 0xF0) {
    snprintf(msg, sizeof msg, "control 0F data F0 reads %02X, expected F0",
             rd8(0xA10003));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec_6_3_port_c_inputs(void)
{
  char msg[200];

  io_reset();
  if (rd8(0xA10007) != 0x7F) {
    snprintf(msg, sizeof msg, "port C data with control 0 reads %02X, expected 7F",
             rd8(0xA10007));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr8(0xA1000D, 0x40);
  if (rd8(0xA10007) != 0x3F) {
    snprintf(msg, sizeof msg, "port C data with control 40 reads %02X, expected 3F",
             rd8(0xA10007));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static unsigned count_irq4_in_frame(unsigned frame)
{
  unsigned count = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++)
    if (irq4_log[i].frame == frame) count++;
  return count;
}

static int test_spec_5_2_reg10_zero(void)
{
  char msg[200];

  setup_run();
  vdp.reg[0] = 0x14;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 0;
  vdp.hint_counter = 0;
  if (run_frames(2)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  if (count_irq4_in_frame(1) != 225) {
    snprintf(msg, sizeof msg, "frame 1 raised %u interrupts, expected 225",
             count_irq4_in_frame(1));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  unsigned seen = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++) {
    if (irq4_log[i].frame != 1) continue;
    int expect = seen == 0 ? 224 : (int)seen - 1;
    if (irq4_log[i].line != expect) {
      snprintf(msg, sizeof msg, "frame 1 interrupt %u entered on line %d, expected %d",
               seen, irq4_log[i].line, expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    seen++;
  }
  return 0;
}

static int test_spec_5_2_reg10_one(void)
{
  char msg[200];

  setup_run();
  vdp.reg[0] = 0x14;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 1;
  vdp.hint_counter = 1;
  if (run_frames(3)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  for (unsigned frame = 1; frame < 3; frame++) {
    if (count_irq4_in_frame(frame) != 112) {
      snprintf(msg, sizeof msg, "frame %u raised %u interrupts, expected 112",
               frame, count_irq4_in_frame(frame));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  unsigned seen = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++) {
    if (irq4_log[i].frame != 1) continue;
    int expect = (int)(2 * seen + 1);
    if (irq4_log[i].line != expect) {
      snprintf(msg, sizeof msg, "frame 1 interrupt %u entered on line %d, expected %d",
               seen, irq4_log[i].line, expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    seen++;
  }
  return 0;
}

static int test_spec_5_2_reg10_two_and_three(void)
{
  char msg[200];

  setup_run();
  vdp.reg[0] = 0x14;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 2;
  vdp.hint_counter = 2;
  if (run_frames(2)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  if (count_irq4_in_frame(1) != 75) {
    snprintf(msg, sizeof msg, "reg10 2 raised %u interrupts, expected 75",
             count_irq4_in_frame(1));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  unsigned seen = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++) {
    if (irq4_log[i].frame != 1) continue;
    int expect = seen == 0 ? 224 : (int)(3 * seen - 1);
    if (irq4_log[i].line != expect) {
      snprintf(msg, sizeof msg, "reg10 2 interrupt %u entered on line %d, expected %d",
               seen, irq4_log[i].line, expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    seen++;
  }

  setup_run();
  vdp.reg[0] = 0x14;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 3;
  vdp.hint_counter = 3;
  if (run_frames(2)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  if (count_irq4_in_frame(1) != 56) {
    snprintf(msg, sizeof msg, "reg10 3 raised %u interrupts, expected 56",
             count_irq4_in_frame(1));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  seen = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++) {
    if (irq4_log[i].frame != 1) continue;
    int expect = (int)(4 * seen + 3);
    if (irq4_log[i].line != expect) {
      snprintf(msg, sizeof msg, "reg10 3 interrupt %u entered on line %d, expected %d",
               seen, irq4_log[i].line, expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    seen++;
  }
  return 0;
}

static int test_spec_5_1_pending_without_enable(void)
{
  char msg[200];

  setup_run();
  vdp.reg[0] = 0x04;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 0;
  vdp.hint_counter = 0;
  if (run_frames(2)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  if (irq4_n != 0) {
    snprintf(msg, sizeof msg, "disabled HINT raised %u level-4 requests", irq4_n);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (vdp.hint_pending == 0) {
    snprintf(msg, sizeof msg, "pending flag not set with the enable clear");
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static void ym_bus(int granted)
{
  hw_frame = 0;
  io_reset();
  if (granted) {
    wr16(0xA11100, 0x0100);
    wr16(0xA11200, 0x0100);
  }
}

static int ym_read_at(const char *what, int64_t start, uint8_t expect, char *msg, size_t n)
{
  g_cpu.cycles = start;
  uint8_t got = rd8(0xA04000);
  if (got != expect) {
    snprintf(msg, n, "%s: read at %lld returned %02X, expected %02X",
             what, (long long)start, got, expect);
    return 0;
  }
  if (g_cpu.cycles != start + 7) {
    snprintf(msg, n, "%s: read at %lld ended at %lld, expected %lld",
             what, (long long)start, (long long)g_cpu.cycles, (long long)start + 7);
    return 0;
  }
  return 1;
}

static int test_spec2_ym_busy_read_without_write(void)
{
  char msg[220];
  static const uint32_t quiet[3] = { 0xA04001, 0xA04002, 0xA04003 };

  ym_bus(1);
  if (!ym_read_at("no write", 1000, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  for (unsigned i = 0; i < 3; i++) {
    g_cpu.cycles = 1000;
    uint8_t got = rd8(quiet[i]);
    if (got != 0x00 || g_cpu.cycles != 1007) {
      snprintf(msg, sizeof msg, "%06X reads %02X, ends at %lld; expected 00 at 1007",
               quiet[i], got, (long long)g_cpu.cycles);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  g_cpu.cycles = 1000;
  if (rd8(0xA04004) != 0xFF) {
    snprintf(msg, sizeof msg, "0xA04004 reads %02X, expected FF", rd8(0xA04004));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  io_reset();
  g_cpu.cycles = 1000;
  if (rd8(0xA04000) != 0xFF || g_cpu.cycles != 1000) {
    snprintf(msg, sizeof msg, "released bus read %02X at %lld, expected FF and no latency",
             rd8(0xA04000), (long long)g_cpu.cycles);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec2_ym_busy_spec_vector_1000_2300_2407(void)
{
  char msg[220];

  ym_bus(1);
  g_cpu.cycles = 1000;
  wr8(0xA04001, 0x2A);
  if (g_cpu.cycles != 1007) {
    snprintf(msg, sizeof msg, "write at 1000 ended at %lld, expected 1007",
             (long long)g_cpu.cycles);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (!ym_read_at("write at 1000, read at 2300", 2300, 0x80, msg, sizeof msg)
      || !ym_read_at("write at 1000, read at 2407", 2407, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec2_ym_busy_window_boundary(void)
{
  char msg[220];

  ym_bus(1);
  g_cpu.cycles = 1000;
  wr8(0xA04001, 0x2A);
  if (!ym_read_at("one clock before the busy end", 2344, 0x80, msg, sizeof msg)
      || !ym_read_at("at the busy end", 2345, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec2_ym_busy_grid_rounding(void)
{
  char msg[220];

  ym_bus(1);
  g_cpu.cycles = 722606;
  wr8(0xA04001, 0x2A);
  if (!ym_read_at("frame-168 write, last busy read", 723988, 0x80, msg, sizeof msg)
      || !ym_read_at("frame-168 write, first idle read", 723989, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  ym_bus(1);
  g_cpu.cycles = 722645;
  wr8(0xA04001, 0x2A);
  if (!ym_read_at("write on the grid, last busy read", 723988, 0x80, msg, sizeof msg)
      || !ym_read_at("write on the grid, first idle read", 723989, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  ym_bus(1);
  g_cpu.cycles = 722646;
  wr8(0xA04001, 0x2A);
  if (!ym_read_at("write past the grid, last busy read", 724030, 0x80, msg, sizeof msg)
      || !ym_read_at("write past the grid, first idle read", 724031, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec2_ym_busy_port_writes(void)
{
  char msg[220];

  ym_bus(1);
  g_cpu.cycles = 1000;
  wr8(0xA04000, 0x2A);
  if (g_cpu.cycles != 1007) {
    snprintf(msg, sizeof msg, "address latch write ended at %lld, expected 1007",
             (long long)g_cpu.cycles);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (!ym_read_at("address latch write", 1100, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  g_cpu.cycles = 2000;
  wr8(0xA04001, 0x2A);
  if (!ym_read_at("port 0 data write, last busy read", 3340, 0x80, msg, sizeof msg)
      || !ym_read_at("port 0 data write, first idle read", 3353, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  g_cpu.cycles = 4000;
  wr8(0xA04003, 0x00);
  if (!ym_read_at("port 1 data write, last busy read", 5360, 0x80, msg, sizeof msg)
      || !ym_read_at("port 1 data write, first idle read", 5369, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  g_cpu.cycles = 6000;
  wr8(0xA04002, 0x11);
  if (!ym_read_at("port 1 address latch write", 6100, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec2_ym_busy_word_write_and_repeat(void)
{
  char msg[220];

  ym_bus(1);
  g_cpu.cycles = 1000;
  wr16(0xA04001, 0x2A5A);
  if (!ym_read_at("word write at 1000", 2000, 0x80, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  g_cpu.cycles = 2330;
  wr8(0xA04001, 0x55);
  if (!ym_read_at("repeat write, first idle read", 3689, 0x00, msg, sizeof msg)
      || !ym_read_at("repeat write, still busy", 3600, 0x80, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }

  ym_bus(0);
  g_cpu.cycles = 5000;
  wr8(0xA04001, 0x2A);
  if (g_cpu.cycles != 5000) {
    snprintf(msg, sizeof msg, "write without the bus ended at %lld, expected 5000",
             (long long)g_cpu.cycles);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  wr16(0xA11100, 0x0100);
  wr16(0xA11200, 0x0100);
  if (!ym_read_at("write without the bus did not start a busy period", 6000, 0x00,
                  msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_spec2_ym_busy_across_frame_end(void)
{
  char msg[220];

  setup_run();
  wr16(0xA11100, 0x0100);
  wr16(0xA11200, 0x0100);
  g_cpu.cycles = 895000;
  wr8(0xA04001, 0x2A);
  g_cpu.cycles = HW_FRAME_MCLK;
  hw_sync(&g_cpu);
  if (hw_frame != 1 || g_cpu.cycles < 0 || g_cpu.cycles > 316) {
    snprintf(msg, sizeof msg, "after the frame end: frame %u, cycles %lld", hw_frame,
             (long long)g_cpu.cycles);
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (hw_time() != HW_FRAME_MCLK + g_cpu.cycles) {
    snprintf(msg, sizeof msg, "hw_time %lld, expected %lld", (long long)hw_time(),
             (long long)(HW_FRAME_MCLK + g_cpu.cycles));
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  if (!ym_read_at("busy window across the frame end, busy", 316, 0x80, msg, sizeof msg)
      || !ym_read_at("busy window across the frame end, idle", 317, 0x00, msg, sizeof msg)) {
    printf("NOT OK %s: %s\n", cur_name, msg);
    return 1;
  }
  return 0;
}

static int test_z80_start_on_a_foreign_image_traps(void)
{
  int status = 0;
  pid_t pid;

  fflush(NULL);
  pid = fork();
  if (pid < 0) {
    printf("NOT OK %s: fork failed\n", cur_name);
    return 1;
  }
  if (pid == 0) {
    if (!freopen("/dev/null", "w", stderr)) _exit(9);
    hw_frame = 0;
    io_reset();
    wr16(0xA11100, 0x0100);
    wr16(0xA11200, 0x0100);
    wr8(0xA00010, 0x5A);
    wr16(0xA11100, 0x0000);
    _exit(0);
  }
  waitpid(pid, &status, 0);
  if (!WIFEXITED(status) || WEXITSTATUS(status) != 3) {
    printf("NOT OK %s: child status %d, expected the Z80 trap's exit status 3\n", cur_name,
           WIFEXITED(status) ? WEXITSTATUS(status) : -1);
    return 1;
  }
  return 0;
}

static int test_spec_5_2_reload_at_line_261(void)
{
  char msg[200];

  setup_run();
  vdp.reg[0] = 0x14;
  vdp.reg[1] = 0x44;
  vdp.reg[10] = 5;
  vdp.hint_counter = 5;
  if (run_frames(3)) {
    printf("NOT OK %s: no frame end\n", cur_name);
    return 1;
  }
  for (unsigned frame = 1; frame < 3; frame++) {
    if (count_irq4_in_frame(frame) != 37) {
      snprintf(msg, sizeof msg, "frame %u raised %u interrupts, expected 37",
               frame, count_irq4_in_frame(frame));
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
  }
  unsigned seen = 0;
  for (unsigned i = 0; i < irq4_n && i < ENTRY_LOG; i++) {
    if (irq4_log[i].frame != 1) continue;
    int expect = (int)(6 * seen + 5);
    if (irq4_log[i].line != expect) {
      snprintf(msg, sizeof msg, "frame 1 interrupt %u entered on line %d, expected %d",
               seen, irq4_log[i].line, expect);
      printf("NOT OK %s: %s\n", cur_name, msg);
      return 1;
    }
    seen++;
  }
  return 0;
}

int main(void)
{
  struct test { const char *name; int (*fn)(void); };
  static const struct test tests[] = {
    { "render-lines-0-223-in-order-each-frame", test_render_order },
    { "scanline-order-224-261-0-223-after-the-reset-frame", test_scanline_order },
    { "reset-phase-first-instruction-at-mclk-784462", test_reset_phase },
    { "dma-update-at-start-line-261-and-every-active-line", test_dma_update_points },
    { "vint-once-per-frame-line-224-between-788-and-1271-first-frame-guarded", test_vint },
    { "hint-14-per-frame-reg10-15-lines-15-31-47-...-223", test_hint },
    { "vblank-status-bit3-set-on-line-224-cleared-on-line-261", test_vblank_status },
    { "bus-refresh-costs-about-14-per-910-master-clocks", test_bus_refresh },
    { "refresh-charged-by-the-cpu-after-hw-sync", test_refresh_after_hw_sync },
    { "frame-end-writes-hashes-ppm-and-state", test_frame_end },
    { "io-pad-th-multiplex-and-vdp-port-dispatch", test_pad },
    { "z80-bus-request-reset-and-ram-mirror", test_z80_bus },
    { "io-sixteen-registers-reset-values-and-word-read", test_io_registers },
    { "io-control-register-write-readback-and-byte-write-decode", test_io_control_registers },
    { "io-serial-register-write-masks-and-read-only-bytes", test_io_serial_registers },
    { "io-boot-probes-port-c-control-is-zero", test_io_boot_probes },
    { "movie-pad-frames-0-1-2-are-none-start-none", test_movie },
    { "spec-6.6-register-reset-values", test_spec_6_6_reset_values },
    { "spec-6.5-reset-clears-pads-z80-ram-and-bus-state", test_spec_6_5_reset_state },
    { "spec-6.2-read-only-and-serial-registers", test_spec_6_2_read_only_and_serial_registers },
    { "spec-6.2-word-read-of-control-and-boot-probe",
      test_spec_6_2_word_read_of_control_and_boot_probe },
    { "spec-6.3-pad-th-truth-table", test_spec_6_3_pad_truth_table },
    { "spec-6.3-pad-th-input-pulls-high", test_spec_6_3_pad_th_input },
    { "spec-6.3-pad-mask-rule", test_spec_6_3_pad_mask_rule },
    { "spec-6.3-port-c-input-bits-read-high", test_spec_6_3_port_c_inputs },
    { "spec-5.2-reg10-zero-requests-on-224-and-every-active-line", test_spec_5_2_reg10_zero },
    { "spec-5.2-reg10-one-requests-on-odd-lines", test_spec_5_2_reg10_one },
    { "spec-5.2-reg10-two-and-three-line-patterns", test_spec_5_2_reg10_two_and_three },
    { "spec-5.1-pending-flag-without-enable", test_spec_5_1_pending_without_enable },
    { "spec-5.2-reload-at-line-261", test_spec_5_2_reload_at_line_261 },
    { "spec2-ym-busy-read-without-write", test_spec2_ym_busy_read_without_write },
    { "spec2-ym-busy-write-1000-read-2300-2407", test_spec2_ym_busy_spec_vector_1000_2300_2407 },
    { "spec2-ym-busy-window-boundary", test_spec2_ym_busy_window_boundary },
    { "spec2-ym-busy-grid-rounding", test_spec2_ym_busy_grid_rounding },
    { "spec2-ym-busy-port-writes", test_spec2_ym_busy_port_writes },
    { "spec2-ym-busy-word-write-and-repeat", test_spec2_ym_busy_word_write_and_repeat },
    { "spec2-ym-busy-across-the-frame-end", test_spec2_ym_busy_across_frame_end },
    { "z80-start-on-a-foreign-image-traps", test_z80_start_on_a_foreign_image_traps },
  };

  /* The platform's reset resets the sound subsystem, which exists only after
     sound_init; the game does this in run_begin. */
  if (!sound_init(rom, ROM_MAX)) {
    printf("FAIL: check-platform-sched sound_init\n");
    return 1;
  }
  for (unsigned i = 0; i < sizeof tests / sizeof tests[0]; i++) {
    cur_name = tests[i].name;
    if (tests[i].fn() == 0) printf("ok %s\n", tests[i].name);
    else failures++;
  }

  if (failures) {
    printf("FAIL: check-platform-sched %d failed\n", failures);
    return 1;
  }
  printf("PASS: check-platform-sched\n");
  return 0;
}
