/* Headless Genesis Plus GX frontend used only as a test oracle. Never linked into the game. */
#include "shared.h"
#include "cpuhook.h"
#include "../../src/platform/movie.h"
#include "../../src/platform/snapshot.h"

t_config config;
uint8_t cart_size = 0xff;

static struct movie movie;
static unsigned frame_no;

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
  (void)width; (void)value;
  if (type != HOOK_M68K_E) return;
  unsigned pc = address & 0xffffff;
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
    "              [--ram-exec-dir DIR]\n");
  exit(2);
}

int main(int argc, char **argv)
{
  const char *rom = NULL, *out = NULL, *movie_path = NULL;
  unsigned frames = 600, frame_every = 0, state_every = 0;
  int coverage = 0;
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
    else usage();
  }
  if (!rom || !out) usage();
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
  if (coverage || ram_exec_dir) set_cpu_hook(hook);

  struct snapshot_writer w;
  if (!snapshot_writer_open(&w, out, frame_every, state_every)) {
    fprintf(stderr, "refemu: cannot write to %s\n", out);
    return 1;
  }

  static int16 audio[48000 * 2];
  static struct snapshot snap;
  static uint32_t fb[SNAP_FB_W * SNAP_FB_H];
  for (frame_no = 0; frame_no < frames; frame_no++) {
    system_frame_gen(0);
    audio_update(audio);
    fill_snapshot(&snap);
    int w0 = bitmap.viewport.w, h0 = bitmap.viewport.h;
    memset(fb, 0, sizeof(fb));
    for (int y = 0; y < h0 && y < SNAP_FB_H; y++)
      for (int x = 0; x < w0 && x < SNAP_FB_W; x++)
        fb[y * SNAP_FB_W + x] = pixels[y * 720 + x] & 0xffffff;
    snapshot_writer_frame(&w, frame_no, &snap, fb, w0, h0);
  }
  snapshot_writer_close(&w);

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
