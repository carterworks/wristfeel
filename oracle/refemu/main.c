/* Headless Genesis Plus GX frontend used only as a test oracle. Never linked into the game. */
#include "shared.h"
#include "cpuhook.h"
#include "../../src/platform/movie.h"
#include "../../src/platform/snapshot.h"

t_config config;
uint8_t cart_size = 0xff;

static struct movie movie;
static unsigned frame_no;

#define BUS_LOG_CAP 200000u
#define Z80_TRACE_WRITES 32

static FILE *ym_log_file, *ym_render_file, *z80_trace_file, *z80_bus_file, *wav_file;
static int64_t sound_base;
static unsigned z80_trace_from, z80_trace_to;
static int z80_trace_enabled;
static int in_z80_access;
static unsigned z80_dump_frame;
static const char *z80_dump_path;
static unsigned bus_log_lines;
static int bus_log_capped;
static uint32_t wav_data_bytes;

#ifdef TIMING_LEAD_TRACE
static FILE *time_trace_file;
static unsigned time_trace_from, time_trace_to = 0xffffffffu;

static void time_trace_record(unsigned pc)
{
  if (frame_no < time_trace_from || frame_no > time_trace_to) return;
  uint32_t rec[4] = {frame_no, pc, (uint32_t)m68k.cycles, (uint32_t)m68k.refresh_cycles};
  fwrite(rec, sizeof(rec), 1, time_trace_file);
}
#endif

struct z80_trace_line {
  int active;
  int64_t time;
  unsigned pc, af, bc, de, hl, ix, iy, sp;
  unsigned nwrites, dropped;
  unsigned addr[Z80_TRACE_WRITES], value[Z80_TRACE_WRITES];
};

static struct z80_trace_line z80_line;

enum { SOUND_YM, SOUND_PSG };

struct sound_event {
  int64_t time;
  unsigned seq;
  unsigned char kind, port, value, who;
};

static struct sound_event *sound_events;
static unsigned sound_event_count, sound_event_cap, sound_event_seq;
static int64_t sound_last_event_time;

static void sound_event_add(int kind, int port, unsigned value, int who, int64_t time)
{
  if (!ym_log_file && !ym_render_file) return;
  if (sound_event_count == sound_event_cap) {
    unsigned next = sound_event_cap ? sound_event_cap * 2 : 1024;
    struct sound_event *grown = realloc(sound_events, next * sizeof(*grown));
    if (!grown) {
      fprintf(stderr, "refemu: out of memory for sound log\n");
      exit(1);
    }
    sound_events = grown;
    sound_event_cap = next;
  }
  struct sound_event *event = &sound_events[sound_event_count++];
  event->time = time;
  event->seq = sound_event_seq++;
  event->kind = (unsigned char)kind;
  event->port = (unsigned char)port;
  event->value = (unsigned char)value;
  event->who = (unsigned char)who;
}

static int sound_event_compare(const void *pa, const void *pb)
{
  const struct sound_event *a = pa, *b = pb;
  if (a->time < b->time) return -1;
  if (a->time > b->time) return 1;
  if (a->seq < b->seq) return -1;
  if (a->seq > b->seq) return 1;
  return 0;
}

static void sound_events_flush(int64_t limit)
{
  if (!sound_event_count) return;
  qsort(sound_events, sound_event_count, sizeof(*sound_events), sound_event_compare);
  unsigned write_count = 0;
  while (write_count < sound_event_count && sound_events[write_count].time < limit)
    write_count++;
  for (unsigned i = 0; i < write_count; i++) {
    const struct sound_event *event = &sound_events[i];
    const char *who = event->who ? "z80" : "m68k";
    sound_last_event_time = event->time;
    if (event->kind == SOUND_YM) {
      if (ym_log_file)
        fprintf(ym_log_file, "%lld ym %u %02x %s\n", (long long)event->time,
                event->port, event->value, who);
      if (ym_render_file)
        fprintf(ym_render_file, "%lld ym %u %u\n", (long long)event->time,
                event->port, event->value);
    } else {
      if (ym_log_file)
        fprintf(ym_log_file, "%lld psg %02x %s\n", (long long)event->time,
                event->value, who);
      if (ym_render_file)
        fprintf(ym_render_file, "%lld psg %u\n", (long long)event->time, event->value);
    }
  }
  if (write_count < sound_event_count) {
    memmove(sound_events, sound_events + write_count,
            (sound_event_count - write_count) * sizeof(*sound_events));
    sound_event_count -= write_count;
  } else {
    sound_event_count = 0;
  }
}

static void psg_log(unsigned cycles, unsigned data)
{
  if (!ym_log_file && !ym_render_file) return;
  sound_event_add(SOUND_PSG, 0, data, in_z80_access, sound_base + (int64_t)cycles);
}

static void psg_log_m68k(int width, unsigned address, unsigned value)
{
  if ((address & 0xff0000) != 0xc00000) return;
  unsigned reg = address & 0xfc;
  if (reg != 0x10 && reg != 0x14) return;
  if (width == 1) {
    if (address & 1) psg_log(m68k.cycles, value);
  } else if (width == 2) {
    psg_log(m68k.cycles, value & 0xff);
  } else if (width == 4) {
    psg_log(m68k.cycles, (value >> 16) & 0xff);
    psg_log(m68k.cycles, value & 0xff);
  }
}

static void z80_trace_note_write(unsigned address, unsigned value)
{
  if (!z80_line.active) return;
  if (!((address >= 0x4000 && address <= 0x7fff) ||
        (address >= 0x1fea && address <= 0x1fff))) return;
  if (z80_line.nwrites < Z80_TRACE_WRITES) {
    z80_line.addr[z80_line.nwrites] = address & 0xffff;
    z80_line.value[z80_line.nwrites] = value & 0xff;
    z80_line.nwrites++;
  } else {
    z80_line.dropped++;
  }
}

static void z80_trace_flush(void)
{
  if (!z80_line.active) return;
  if (z80_trace_file) {
    fprintf(z80_trace_file, "%lld %04x %04x %04x %04x %04x %04x %04x %04x",
            (long long)z80_line.time, z80_line.pc, z80_line.af, z80_line.bc,
            z80_line.de, z80_line.hl, z80_line.ix, z80_line.iy, z80_line.sp);
    for (unsigned i = 0; i < z80_line.nwrites; i++)
      fprintf(z80_trace_file, " w %04x:%02x", z80_line.addr[i], z80_line.value[i]);
    if (z80_line.dropped) fprintf(z80_trace_file, " more=%u", z80_line.dropped);
    fputc('\n', z80_trace_file);
  }
  z80_line.active = 0;
}

static void bus_log(unsigned address, unsigned value, int width, int is_write)
{
  if (!z80_bus_file || bus_log_capped) return;
  address &= 0xffffff;
  int is_control = (address & 0xfffffe) == 0xa11100 || (address & 0xfffffe) == 0xa11200;
  if (!is_control) {
    if (address < 0xa00000 || address > 0xa0ffff) return;
    unsigned offset = address & 0x1fff;
    int is_mailbox = offset >= 0x1fea && offset <= 0x1fff;
    if (!is_mailbox && frame_no > 170) return;
  }
  if (bus_log_lines >= BUS_LOG_CAP) {
    bus_log_capped = 1;
    return;
  }
  unsigned mask = width >= 4 ? 0xffffffffu : ((1u << (width * 8)) - 1);
  fprintf(z80_bus_file, "%lld %06x %0*x %c %d frame=%u\n",
          (long long)(sound_base + (int64_t)m68k.cycles), address, width * 2,
          value & mask, is_write ? 'w' : 'r', width, frame_no);
  bus_log_lines++;
}

static void (*fm_write_original)(unsigned int, unsigned int, unsigned int);

static void refsound_fm_write(unsigned int cycles, unsigned int address, unsigned int value)
{
  if (ym_log_file || ym_render_file)
    sound_event_add(SOUND_YM, address & 3, value, in_z80_access,
                    sound_base + (int64_t)cycles);
  fm_write_original(cycles, address, value);
}

static void (*z80_writemem_original)(unsigned int, unsigned char);

static void refsound_z80_writemem(unsigned int address, unsigned char data)
{
  int saved = in_z80_access;
  in_z80_access = 1;
  z80_trace_note_write(address, data);
  z80_writemem_original(address, data);
  in_z80_access = saved;
}

static void (*z80_writeport_original)(unsigned int, unsigned char);

static void refsound_z80_writeport(unsigned int port, unsigned char data)
{
  int saved = in_z80_access;
  in_z80_access = 1;
  if ((port & 0xc1) == 0x40 || (port & 0xc1) == 0x41) psg_log(Z80.cycles, data);
  z80_writeport_original(port, data);
  in_z80_access = saved;
}

#ifdef REFSOUND_Z80_TRACE
void __real_z80_run(unsigned int cycles);

void __wrap_z80_run(unsigned int cycles)
{
  if (!z80_trace_enabled || frame_no < z80_trace_from || frame_no > z80_trace_to) {
    __real_z80_run(cycles);
    return;
  }
  while (Z80.cycles < cycles) {
    z80_trace_flush();
    int interrupt = Z80.irq_state && Z80.iff1 && !Z80.after_ei;
    if (!interrupt) {
      z80_line.active = 1;
      z80_line.time = sound_base + (int64_t)Z80.cycles;
      z80_line.pc = Z80.pc.w.l;
      z80_line.af = Z80.af.w.l;
      z80_line.bc = Z80.bc.w.l;
      z80_line.de = Z80.de.w.l;
      z80_line.hl = Z80.hl.w.l;
      z80_line.ix = Z80.ix.w.l;
      z80_line.iy = Z80.iy.w.l;
      z80_line.sp = Z80.sp.w.l;
      z80_line.nwrites = 0;
      z80_line.dropped = 0;
    }
    unsigned int target = Z80.cycles + 1;
    if (target == 0) break;
    __real_z80_run(target);
  }
  z80_trace_flush();
}
#endif

static void wav_put32(uint32_t value)
{
  uint8_t b[4] = { value, value >> 8, value >> 16, value >> 24 };
  fwrite(b, 1, sizeof(b), wav_file);
}

static void wav_put16(uint16_t value)
{
  uint8_t b[2] = { value, value >> 8 };
  fwrite(b, 1, sizeof(b), wav_file);
}

static int wav_open(const char *path)
{
  wav_file = fopen(path, "wb");
  if (!wav_file) return 0;
  fwrite("RIFF", 1, 4, wav_file);
  wav_put32(0);
  fwrite("WAVEfmt ", 1, 8, wav_file);
  wav_put32(16);
  wav_put16(1);
  wav_put16(2);
  wav_put32(48000);
  wav_put32(48000 * 4);
  wav_put16(4);
  wav_put16(16);
  fwrite("data", 1, 4, wav_file);
  wav_put32(0);
  wav_data_bytes = 0;
  return 1;
}

static void wav_write(const int16_t *samples, unsigned count)
{
  static uint8_t buffer[48000 * 4];
  for (unsigned i = 0; i < count * 2; i++) {
    uint16_t value = (uint16_t)samples[i];
    buffer[i * 2] = value & 0xff;
    buffer[i * 2 + 1] = value >> 8;
  }
  fwrite(buffer, 2, count * 2, wav_file);
  wav_data_bytes += count * 4;
}

static void wav_close(void)
{
  if (!wav_file) return;
  fseek(wav_file, 4, SEEK_SET);
  wav_put32(36 + wav_data_bytes);
  fseek(wav_file, 40, SEEK_SET);
  wav_put32(wav_data_bytes);
  fclose(wav_file);
  wav_file = NULL;
}

static void z80_ram_dump(void)
{
  FILE *f = fopen(z80_dump_path, "wb");
  if (!f) {
    fprintf(stderr, "refemu: cannot write %s\n", z80_dump_path);
    exit(1);
  }
  fwrite(zram, 1, sizeof(zram), f);
  fclose(f);
}

void error(char *format, ...)
{
  (void)format;
}

int load_archive(char *filename, unsigned char *buffer, int maxsize, char *extension)
{
  FILE *f = fopen(filename, "rb");
  if (!f) return 0;
  int size = (int)fread(buffer, 1, maxsize, f);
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

int refemu_input_update(void)
{
  input.pad[0] = movie_buttons(&movie, frame_no);
  return 1;
}

void set_config_defaults(void)
{
  config.psg_preamp = 150;
  config.fm_preamp = 100;
  config.cdda_volume = 100;
  config.pcm_volume = 100;
  config.hq_fm = 1;
  config.hq_psg = 1;
  config.filter = 0;
  config.low_freq = 200;
  config.high_freq = 8000;
  config.lg = 100;
  config.mg = 100;
  config.hg = 100;
  config.lp_range = 0x9999;
  config.ym2612 = YM2612_DISCRETE;
  config.ym2413 = 2;
  config.addr_error = 1;
  config.cd_latency = 1;
  config.enhanced_vscroll_limit = 8;
  input.system[0] = SYSTEM_GAMEPAD;
  input.system[1] = SYSTEM_GAMEPAD;
  for (int i = 0; i < MAX_INPUTS; i++)
    config.input[i].padtype = DEVICE_PAD3B;
}

#define ROM_LIMIT 0x400000
#define RAM_LIMIT 0xE00000
static uint8 *cov;
static unsigned prev_pc = 0xffffffff, prev_op;
static uint16 prev_op16;

static const char *ram_exec_dir;
static unsigned ram_seq, ram_insns, last_ram_pc;
static int ram_visit_active, rom_seen;
static unsigned ram_seen_pc[4096], ram_seen_count, ram_dump_count;

static int ram_pc_seen(unsigned pc)
{
  for (unsigned i = 0; i < ram_seen_count; i++)
    if (ram_seen_pc[i] == pc) return 1;
  return 0;
}

static void ram_dump_write(unsigned seq, unsigned pc)
{
  if (ram_seen_count == sizeof(ram_seen_pc) / sizeof(ram_seen_pc[0])) return;
  if (ram_pc_seen(pc)) return;
  ram_seen_pc[ram_seen_count++] = pc;
  if (ram_dump_count >= 200) return;

  static uint8_t ram[0x10000];
  for (int i = 0; i < 0x10000; i += 2) {
    ram[i] = work_ram[i + 1];
    ram[i + 1] = work_ram[i];
  }
  char path[4096];
  snprintf(path, sizeof(path), "%s/ram_%04u_%06x.bin", ram_exec_dir, seq, pc);
  FILE *f = fopen(path, "wb");
  if (!f) return;
  fwrite(ram, 1, sizeof(ram), f);
  fclose(f);
  ram_dump_count++;
}

static void ram_exec_trace(unsigned pc, unsigned from, unsigned from_op)
{
  if (!ram_exec_dir) return;
  if (pc >= RAM_LIMIT) {
    if (!ram_visit_active) {
      if (!rom_seen) return;
      ram_visit_active = 1;
      ram_insns = 0;
      ram_seq++;
      char path[4096];
      snprintf(path, sizeof(path), "%s/entries.txt", ram_exec_dir);
      FILE *f = fopen(path, "a");
      if (f) {
        fprintf(f, "frame=%u pc=%06x from=%06x from_opcode=%04x a7=%08x seq=%u\n",
                frame_no, pc, from, from_op, (unsigned)m68k.dar[15], ram_seq);
        fclose(f);
      }
      ram_dump_write(ram_seq, pc);
    }
    last_ram_pc = pc;
    ram_insns++;
  } else if (ram_visit_active) {
    ram_visit_active = 0;
    char path[4096];
    snprintf(path, sizeof(path), "%s/entries.txt", ram_exec_dir);
    FILE *f = fopen(path, "a");
    if (f) {
      fprintf(f, "leave frame=%u pc=%06x last_ram_pc=%06x ram_insns=%u seq=%u\n",
              frame_no, pc, last_ram_pc, ram_insns, ram_seq);
      fclose(f);
    }
  }
  if (pc < ROM_LIMIT) rom_seen = 1;
}

#define EDGE_SLOTS (1u << 20)
static struct edge { unsigned from, to; char kind; } *edges;

static void edge_add(char kind, unsigned from, unsigned to)
{
  unsigned h = (from * 2654435761u ^ to * 40503u ^ (unsigned)kind) & (EDGE_SLOTS - 1);
  for (;;) {
    struct edge *e = &edges[h];
    if (!e->kind) { e->kind = kind; e->from = from; e->to = to; return; }
    if (e->kind == kind && e->from == from && e->to == to) return;
    h = (h + 1) & (EDGE_SLOTS - 1);
  }
}

static int ea_is_static(unsigned op)
{
  unsigned mode = (op >> 3) & 7, reg = op & 7;
  return mode == 7 && (reg == 0 || reg == 1 || reg == 2);
}

static void hook(hook_type_t type, int width, unsigned int address, unsigned int value)
{
  if (type == HOOK_M68K_R || type == HOOK_M68K_W) {
    int is_write = type == HOOK_M68K_W;
    if (z80_bus_file) bus_log(address, value, width, is_write);
    if (is_write && (ym_log_file || ym_render_file)) psg_log_m68k(width, address, value);
    return;
  }
  if (type != HOOK_M68K_E) return;
  unsigned pc = address & 0xffffff;
#ifdef TIMING_LEAD_TRACE
  if (time_trace_file) time_trace_record(pc);
#endif
  if (cov && pc < ROM_LIMIT) cov[pc] |= 1;
  else if (edges) edge_add('x', pc, pc);
  if (edges && prev_pc != 0xffffffff) {
    unsigned op = prev_op;
    int into_ram = pc >= RAM_LIMIT;
    if ((op & 0xffc0) == 0x4ec0 && (!ea_is_static(op) || into_ram)) edge_add('j', prev_pc, pc);
    else if ((op & 0xffc0) == 0x4e80 && (!ea_is_static(op) || into_ram)) edge_add('c', prev_pc, pc);
    else if (op == 0x4e75) edge_add('r', prev_pc, pc);
    else if (op == 0x4e73) edge_add('e', prev_pc, pc);
    else if (op == 0x4e77) edge_add('R', prev_pc, pc);
  }
  ram_exec_trace(pc, prev_pc, prev_op);
  prev_pc = pc;
  memcpy(&prev_op16, m68k.memory_map[(pc >> 16) & 0xff].base + (pc & 0xfffe), 2);
  prev_op = prev_op16;
}

static void fill_snapshot(struct snapshot *s)
{
  for (int i = 0; i < 0x10000; i += 2) {
    s->ram[i] = work_ram[i + 1];
    s->ram[i + 1] = work_ram[i];
    s->vram[i] = vram[i + 1];
    s->vram[i + 1] = vram[i];
  }
  /* The core defines cram/vsram with 4-byte alignment but declares them as plain arrays, so
     the compiler would wrongly assume the ABI's 16-byte array alignment and emit aligned loads. */
  uint8 *volatile cram_p = cram, *volatile vsram_p = vsram;
  for (int i = 0; i < 64; i++) {
    uint16 p;
    memcpy(&p, cram_p + (i << 1), 2);
    unsigned c = ((p & 0x1c0) << 3) | ((p & 0x038) << 2) | ((p & 0x007) << 1);
    s->cram[i * 2] = c >> 8;
    s->cram[i * 2 + 1] = c & 0xff;
  }
  for (int i = 0; i < 40; i++) {
    uint16 v;
    memcpy(&v, vsram_p + (i << 1), 2);
    s->vsram[i * 2] = v >> 8;
    s->vsram[i * 2 + 1] = v & 0xff;
  }
  memcpy(s->vdp_regs, reg, 24);
  for (int i = 0; i < 16; i++) s->cpu[i] = m68k.dar[i];
  s->cpu[16] = m68k_get_reg(M68K_REG_PC);
  s->cpu[17] = m68k_get_reg(M68K_REG_SR);
}

static void usage(void)
{
  fprintf(stderr,
    "usage: refemu --rom FILE --out DIR [--movie FILE] [--frames N]\n"
    "              [--frame-every K] [--state-every K] [--coverage]\n"
    "              [--ram-exec-dir DIR]\n"
    "              [--ym-log FILE] [--ym-render-log FILE] [--audio-wav FILE]\n"
    "              [--z80-trace FILE --z80-trace-from F --z80-trace-to F]\n"
    "              [--z80-ram-dump FILE --at-frame F] [--z80-bus-log FILE]\n");
  exit(2);
}

int main(int argc, char **argv)
{
  const char *rom = NULL, *out = NULL, *movie_path = NULL;
  const char *ym_log_path = NULL, *ym_render_path = NULL, *wav_path = NULL;
  const char *z80_trace_path = NULL, *z80_bus_path = NULL;
  unsigned frames = 600, frame_every = 0, state_every = 0;
  unsigned trace_from_opt = 0, trace_to_opt = 0xffffffffu;
  unsigned z80_at_frame = 0;
  int coverage = 0, have_at_frame = 0;
  for (int i = 1; i < argc; i++) {
    const char *a = argv[i];
    const char *v = i + 1 < argc ? argv[i + 1] : NULL;
    if (!strcmp(a, "--coverage")) coverage = 1;
    else if (!v) usage();
    else if (!strcmp(a, "--rom")) rom = v, i++;
    else if (!strcmp(a, "--out")) out = v, i++;
    else if (!strcmp(a, "--movie")) movie_path = v, i++;
    else if (!strcmp(a, "--frames")) frames = strtoul(v, NULL, 0), i++;
    else if (!strcmp(a, "--frame-every")) frame_every = strtoul(v, NULL, 0), i++;
    else if (!strcmp(a, "--state-every")) state_every = strtoul(v, NULL, 0), i++;
    else if (!strcmp(a, "--ram-exec-dir")) ram_exec_dir = v, i++;
    else if (!strcmp(a, "--ym-log")) ym_log_path = v, i++;
    else if (!strcmp(a, "--ym-render-log")) ym_render_path = v, i++;
    else if (!strcmp(a, "--audio-wav")) wav_path = v, i++;
    else if (!strcmp(a, "--z80-trace")) z80_trace_path = v, i++;
    else if (!strcmp(a, "--z80-trace-from")) trace_from_opt = strtoul(v, NULL, 0), i++;
    else if (!strcmp(a, "--z80-trace-to")) trace_to_opt = strtoul(v, NULL, 0), i++;
    else if (!strcmp(a, "--z80-ram-dump")) z80_dump_path = v, i++;
    else if (!strcmp(a, "--at-frame")) z80_at_frame = strtoul(v, NULL, 0), have_at_frame = 1, i++;
    else if (!strcmp(a, "--z80-bus-log")) z80_bus_path = v, i++;
#ifdef TIMING_LEAD_TRACE
    else if (!strcmp(a, "--m68k-time-trace")) {
      time_trace_file = fopen(v, "wb");
      if (!time_trace_file) {
        fprintf(stderr, "refemu: cannot write %s\n", v);
        return 1;
      }
      i++;
    }
    else if (!strcmp(a, "--time-from")) time_trace_from = strtoul(v, NULL, 0), i++;
    else if (!strcmp(a, "--time-to")) time_trace_to = strtoul(v, NULL, 0), i++;
#endif
    else usage();
  }
  if (!rom || !out) usage();
  if (z80_dump_path && !have_at_frame) usage();
  if (z80_trace_path && trace_from_opt > trace_to_opt) usage();
#ifndef REFSOUND_Z80_TRACE
  if (z80_trace_path) {
    fprintf(stderr, "refemu: --z80-trace needs build/oracle/refemu-sound\n");
    return 1;
  }
#endif
  if (movie_path && !movie_load(&movie, movie_path)) {
    fprintf(stderr, "refemu: cannot read movie %s\n", movie_path);
    return 1;
  }

  set_config_defaults();
  system_bios = 0;
  memset(boot_rom, 0xff, sizeof(boot_rom));

  static uint32_t pixels[720 * 576];
  memset(&bitmap, 0, sizeof(bitmap));
  bitmap.width = 720;
  bitmap.height = 576;
  bitmap.pitch = 720 * 4;
  bitmap.data = (uint8 *)pixels;
  bitmap.viewport.changed = 3;

  if (!load_rom((char *)rom)) {
    fprintf(stderr, "refemu: cannot load %s\n", rom);
    return 1;
  }
  audio_init(48000, 0);
  system_init();
  system_reset();

  if (coverage) {
    cov = calloc(ROM_LIMIT, 1);
    edges = calloc(EDGE_SLOTS, sizeof(*edges));
  }
  if (ram_exec_dir) {
    mkdir(ram_exec_dir, 0777);
    char path[4096];
    snprintf(path, sizeof(path), "%s/entries.txt", ram_exec_dir);
    FILE *f = fopen(path, "w");
    if (!f) {
      fprintf(stderr, "refemu: cannot write to %s\n", ram_exec_dir);
      return 1;
    }
    fclose(f);
  }

  if (ym_log_path) {
    ym_log_file = fopen(ym_log_path, "w");
    if (!ym_log_file) {
      fprintf(stderr, "refemu: cannot write %s\n", ym_log_path);
      return 1;
    }
  }
  if (ym_render_path) {
    ym_render_file = fopen(ym_render_path, "w");
    if (!ym_render_file) {
      fprintf(stderr, "refemu: cannot write %s\n", ym_render_path);
      return 1;
    }
  }
  if (z80_trace_path) {
    z80_trace_file = fopen(z80_trace_path, "w");
    if (!z80_trace_file) {
      fprintf(stderr, "refemu: cannot write %s\n", z80_trace_path);
      return 1;
    }
    fprintf(z80_trace_file, "# time pc af bc de hl ix iy sp [w addr:value ...]\n");
    z80_trace_from = trace_from_opt;
    z80_trace_to = trace_to_opt;
    z80_trace_enabled = 1;
  }
  if (z80_bus_path) {
    z80_bus_file = fopen(z80_bus_path, "w");
    if (!z80_bus_file) {
      fprintf(stderr, "refemu: cannot write %s\n", z80_bus_path);
      return 1;
    }
    fprintf(z80_bus_file, "# time address value r/w width frame\n");
  }
  if (wav_path && !wav_open(wav_path)) {
    fprintf(stderr, "refemu: cannot write %s\n", wav_path);
    return 1;
  }

  if (ym_log_file || ym_render_file || z80_trace_file) {
    z80_writemem_original = z80_writemem;
    z80_writemem = refsound_z80_writemem;
  }
  if (ym_log_file || ym_render_file) {
    fm_write_original = fm_write;
    fm_write = refsound_fm_write;
    z80_writeport_original = z80_writeport;
    z80_writeport = refsound_z80_writeport;
  }
  int want_hook = coverage || ram_exec_dir || z80_bus_file || ym_log_file || ym_render_file;
#ifdef TIMING_LEAD_TRACE
  want_hook = want_hook || time_trace_file;
#endif
  if (want_hook) set_cpu_hook(hook);

  struct snapshot_writer w;
  if (!snapshot_writer_open(&w, out, frame_every, state_every)) {
    fprintf(stderr, "refemu: cannot write to %s\n", out);
    return 1;
  }

  static int16 audio[48000 * 2];
  static struct snapshot snap;
  static uint32_t fb[SNAP_FB_W * SNAP_FB_H];
  z80_dump_frame = z80_at_frame;
  for (frame_no = 0; frame_no < frames; frame_no++) {
    if (ym_log_file)
      fprintf(ym_log_file, "frame %u %lld\n", frame_no, (long long)sound_base);
    system_frame_gen(0);
    unsigned audio_samples = (unsigned)audio_update(audio);
    if (wav_file) wav_write(audio, audio_samples);
    if (z80_dump_path && frame_no == z80_dump_frame) z80_ram_dump();
    fill_snapshot(&snap);
    int w0 = bitmap.viewport.w, h0 = bitmap.viewport.h;
    memset(fb, 0, sizeof(fb));
    for (int y = 0; y < h0 && y < SNAP_FB_H; y++)
      for (int x = 0; x < w0 && x < SNAP_FB_W; x++)
        fb[y * SNAP_FB_W + x] = pixels[y * 720 + x] & 0xffffff;
    snapshot_writer_frame(&w, frame_no, &snap, fb, w0, h0);
    sound_events_flush(sound_base + mcycles_vdp);
    sound_base += mcycles_vdp;
  }
  snapshot_writer_close(&w);
  sound_events_flush(INT64_MAX);
  if (sound_last_event_time > sound_base) sound_base = sound_last_event_time;

  if (ym_log_file) {
    fprintf(ym_log_file, "end %lld\n", (long long)sound_base);
    fclose(ym_log_file);
  }
  if (ym_render_file) {
    fprintf(ym_render_file, "end %lld\n", (long long)sound_base);
    fclose(ym_render_file);
  }
  if (z80_trace_file) {
    z80_trace_flush();
    fclose(z80_trace_file);
  }
  if (z80_bus_file) {
    if (bus_log_capped) fprintf(z80_bus_file, "capped %u\n", bus_log_lines);
    fclose(z80_bus_file);
  }
  wav_close();
#ifdef TIMING_LEAD_TRACE
  if (time_trace_file) fclose(time_trace_file);
#endif

  if (coverage) {
    char path[4096];
    snprintf(path, sizeof(path), "%s/coverage.bin", out);
    FILE *f = fopen(path, "wb");
    fwrite(cov, 1, cart.romsize < ROM_LIMIT ? cart.romsize : ROM_LIMIT, f);
    fclose(f);
    snprintf(path, sizeof(path), "%s/edges.txt", out);
    f = fopen(path, "w");
    for (unsigned i = 0; i < EDGE_SLOTS; i++)
      if (edges[i].kind)
        fprintf(f, "%c %06x %06x\n", edges[i].kind, edges[i].from, edges[i].to);
    fclose(f);
  }
  return 0;
}
