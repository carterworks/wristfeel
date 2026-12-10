#include "sound.h"

#include "audio.h"
#include "psg.h"
#include "ym2612.h"
#include "z80.h"

#include <stdlib.h>
#include <string.h>

#define Z80_MCLK_PER_T 15
/* docs/notes/sound_wiring.md 2.3: the reference's DAC cadence is 429, 432 or
   435 T-states for 0, 1 or 2 reads through the banked window per sample, so a
   Z80 access to the 68000 bus costs 3 extra T-states. */
#define BANKED_ACCESS_WAIT_T 3
/* timing_spec_2.md 3.7, on the same frame-anchored grid io.c used, so the
   68000's busy polls see exactly the deadlines they saw before. */
#define YM_BUSY_GRID_MCLK 42
#define YM_BUSY_MCLK 1344
#define SEGA_CLEAR_STUB_ROM 0x0002CA
#define SEGA_CLEAR_STUB_SIZE 38
#define FM_CHUNK 1024
#define PSG_CHUNK 4096
#define LOG_CAPACITY 8192

struct log_event {
  int64_t time;
  uint32_t order;
  uint8_t is_psg;
  uint8_t port;
  uint8_t value;
  uint8_t who;
};

/* Static, so that a harness driving io and the scheduler without sound_init
   (no cartridge, no mixer) still has chips to reset and write; such a frame
   produces no output. */
static struct ym2612 ym_chip;
static struct psg psg_chip;

static struct {
  const uint8_t *rom;
  uint32_t rom_size;
  uint8_t ram[0x2000];
  uint16_t bank;
  int requested;
  int released;
  int parked;
  int64_t z80_base;
  int64_t frame_start;
  int64_t mixed_until;
  int64_t busy_end;
  struct ym2612 *ym;
  struct psg *psg;
  struct audio_mixer mixer;
  int mixer_ready;
  int16_t fm[2 * FM_CHUNK];
  int16_t psg_out[PSG_CHUNK];
  uint64_t hash;
  struct sound_stats stats;
  sound_write_hook hook;
  FILE *log;
  unsigned log_frame;
  struct log_event events[LOG_CAPACITY];
  size_t event_count;
  uint32_t event_order;
  int64_t last_m68k_time;
  struct wav_writer wav;
  int wav_open;
} s = { .ym = &ym_chip, .psg = &psg_chip };

static void attach_chips(void)
{
  s.ym = &ym_chip;
  s.psg = &psg_chip;
}

static int64_t z80_now(void)
{
  return s.z80_base + g_z80.cycles * Z80_MCLK_PER_T;
}

static int z80_running(void)
{
  return s.released && !s.requested && g_z80.image_ok;
}

static void z80_advance(int64_t target)
{
  int64_t start, now;

  if (!z80_running()) return;
  now = z80_now();
  if (target <= now) return;
  start = g_z80.cycles;
  z80_run(&g_z80, (target - now + Z80_MCLK_PER_T - 1) / Z80_MCLK_PER_T);
  s.stats.z80_tstates += (uint64_t)(g_z80.cycles - start);
}

static int ram_is_boot_leftover(void)
{
  size_t start = 0;

  if (s.rom_size >= SEGA_CLEAR_STUB_ROM + SEGA_CLEAR_STUB_SIZE &&
      memcmp(s.ram, s.rom + SEGA_CLEAR_STUB_ROM, SEGA_CLEAR_STUB_SIZE) == 0)
    start = SEGA_CLEAR_STUB_SIZE;
  for (size_t i = start; i < sizeof s.ram; i++)
    if (s.ram[i] != 0) return 0;
  return 1;
}

/* sound_wiring.md 2.4: the Z80 runs only the translated driver image.  The
   two other states it is released into in this game (the Sega clear stub at
   frame 0, zero-filled RAM) have no effect the 68000 can observe before it
   clears and reloads the RAM, so the Z80 is parked there; anything else is
   missing knowledge and traps. */
static void z80_start(int64_t now)
{
  const struct z80_image *image = &z80_driver_image;
  int64_t resume = (now + Z80_MCLK_PER_T - 1) / Z80_MCLK_PER_T * Z80_MCLK_PER_T;

  /* sound_wiring.md 2.2 (MEASURED): the Z80 clock runs on the absolute
     15-master-clock grid and resumes on the first grid point at or after the
     release. */
  if (z80_now() < resume) s.z80_base = resume - g_z80.cycles * Z80_MCLK_PER_T;
  if (g_z80.image_ok || s.parked) return;
  if (memcmp(s.ram + image->base, image->bytes, image->size) == 0) {
    g_z80.image = image;
    z80_image_loaded(&g_z80);
    s.stats.image_loads++;
    return;
  }
  if (ram_is_boot_leftover()) {
    s.parked = 1;
    s.stats.parks++;
    return;
  }
  z80_trap(&g_z80, "reset released with a Z80 RAM image that is not the driver");
}

static void log_flush(int64_t end);

static void log_event(int64_t time, int is_psg, unsigned port, uint8_t value,
                      enum sound_source who)
{
  struct log_event *e;

  if (s.hook) s.hook(time, is_psg, port, value, who);
  if (!s.log) return;
  if (who == SOUND_M68K) s.last_m68k_time = time;
  /* A frame holds about 500 writes.  If the buffer still fills, everything
     before both processors' current positions is final and can be written. */
  if (s.event_count == LOG_CAPACITY) {
    int64_t z80 = z80_running() ? z80_now() : time;
    log_flush(z80 < s.last_m68k_time ? z80 : s.last_m68k_time);
    if (s.event_count == LOG_CAPACITY) log_flush(INT64_MAX);
  }
  e = &s.events[s.event_count++];
  e->time = time;
  e->order = s.event_order++;
  e->is_psg = (uint8_t)is_psg;
  e->port = (uint8_t)port;
  e->value = value;
  e->who = (uint8_t)who;
}

static int event_before(const struct log_event *a, const struct log_event *b)
{
  return a->time < b->time || (a->time == b->time && a->order < b->order);
}

static void log_flush(int64_t end)
{
  size_t kept = 0;

  if (!s.log) return;
  for (size_t i = 1; i < s.event_count; i++) {
    struct log_event e = s.events[i];
    size_t j = i;
    while (j > 0 && event_before(&e, &s.events[j - 1])) {
      s.events[j] = s.events[j - 1];
      j--;
    }
    s.events[j] = e;
  }
  for (size_t i = 0; i < s.event_count; i++) {
    const struct log_event *e = &s.events[i];
    const char *who = e->who == SOUND_Z80 ? "z80" : "m68k";
    if (e->time >= end) {
      s.events[kept++] = *e;
      continue;
    }
    if (e->is_psg)
      fprintf(s.log, "%lld psg %02x %s\n", (long long)e->time, e->value, who);
    else
      fprintf(s.log, "%lld ym %u %02x %s\n", (long long)e->time, e->port, e->value, who);
  }
  s.event_count = kept;
}

static uint8_t ym_status(int64_t now)
{
  uint8_t timers = (uint8_t)(ym2612_read_status(s.ym, (uint64_t)now) & 0x03);
  return (uint8_t)(timers | (now < s.busy_end ? 0x80 : 0x00));
}

static void ym_write(unsigned port, uint8_t value, int64_t now, enum sound_source who)
{
  if (port & 1) {
    int64_t offset = now - s.frame_start;
    int64_t steps = offset / YM_BUSY_GRID_MCLK + (offset % YM_BUSY_GRID_MCLK > 0);
    s.busy_end = s.frame_start + steps * YM_BUSY_GRID_MCLK + YM_BUSY_MCLK;
    if (s.ym->address == 0x2A && s.ym->address_part == 0) s.stats.dac_writes++;
  }
  ym2612_write(s.ym, port, value, (uint64_t)now);
  s.stats.ym_writes[who]++;
  log_event(now, 0, port, value, who);
}

static void psg_write_at(uint8_t value, int64_t now, enum sound_source who)
{
  psg_write(s.psg, value, (uint64_t)now);
  s.stats.psg_writes[who]++;
  log_event(now, 1, 0, value, who);
}

static void bank_write(uint8_t value)
{
  s.bank = (uint16_t)(((s.bank >> 1) | ((value & 1u) << 8)) & 0x1FF);
}

static void ram_store(uint16_t addr, uint8_t value)
{
  uint16_t offset = addr & 0x1FFF;

  if (s.ram[offset] == value) return;
  z80_code_write(&g_z80, offset);
  s.ram[offset] = value;
}

uint8_t z80_read8(struct z80 *z, uint16_t addr)
{
  uint32_t m68k_addr;

  if (addr < 0x4000) return s.ram[addr & 0x1FFF];
  if (addr < 0x6000) {
    if ((addr & 3) == 0) return ym_status(z80_now());
    z80_trap(z, "Z80 read of YM data port %04X", addr);
  }
  if (addr < 0x8000) {
    if (addr < 0x6100) return 0xFF;
    z80_trap(z, "Z80 read of unmapped %04X", addr);
  }
  z->cycles += BANKED_ACCESS_WAIT_T;
  s.stats.z80_banked_reads++;
  m68k_addr = ((uint32_t)s.bank << 15) | (addr & 0x7FFFu);
  if (m68k_addr >= 0x400000) z80_trap(z, "banked read of 68000 address %06X", m68k_addr);
  return m68k_addr < s.rom_size ? s.rom[m68k_addr] : 0xFF;
}

void z80_write8(struct z80 *z, uint16_t addr, uint8_t value)
{
  uint32_t m68k_addr;

  if (addr < 0x4000) {
    ram_store(addr, value);
    return;
  }
  if (addr < 0x6000) {
    ym_write(addr & 3u, value, z80_now(), SOUND_Z80);
    return;
  }
  if (addr < 0x6100) {
    bank_write(value);
    return;
  }
  if (addr >= 0x7F11 && addr <= 0x7F17 && (addr & 1)) {
    psg_write_at(value, z80_now(), SOUND_Z80);
    return;
  }
  if (addr < 0x8000) z80_trap(z, "Z80 write %02X to unmapped %04X", value, addr);
  z->cycles += BANKED_ACCESS_WAIT_T;
  m68k_addr = ((uint32_t)s.bank << 15) | (addr & 0x7FFFu);
  if (m68k_addr >= 0x400000)
    z80_trap(z, "banked write %02X to 68000 address %06X", value, m68k_addr);
}

uint8_t z80_in(struct z80 *z, uint16_t port)
{
  z80_trap(z, "Z80 IN from port %04X", port);
}

void z80_out(struct z80 *z, uint16_t port, uint8_t value)
{
  z80_trap(z, "Z80 OUT %02X to port %04X", value, port);
}

uint8_t z80_int_ack(struct z80 *z)
{
  z80_trap(z, "Z80 interrupt acknowledge in mode 2");
}

int sound_init(const uint8_t *rom, uint32_t rom_size)
{
  sound_shutdown();
  s.rom = rom;
  s.rom_size = rom_size;
  if (!audio_mixer_init(&s.mixer)) {
    sound_shutdown();
    return 0;
  }
  s.mixer_ready = 1;
  /* sound_wiring.md 4.1 (MEASURED): the reference game audio is the plain sum
     of the FM and PSG outputs, scaled by 0.98; unity keeps both chips at the
     full-scale levels of ym2612_spec.md and psg_spec.md, saturating like the
     reference's 16-bit output. */
  audio_mixer_set_gain(&s.mixer, 32768, 32768);
  sound_reset();
  return 1;
}

void sound_shutdown(void)
{
  sound_log_close();
  sound_wav_close();
  if (s.mixer_ready) audio_mixer_destroy(&s.mixer);
  memset(&s, 0, sizeof s);
  attach_chips();
}

void sound_reset(void)
{
  memset(s.ram, 0, sizeof s.ram);
  s.bank = 0;
  s.requested = 0;
  s.released = 0;
  s.parked = 0;
  s.z80_base = 0;
  s.frame_start = 0;
  s.mixed_until = 0;
  s.busy_end = 0;
  z80_reset(&g_z80);
  g_z80.image = &z80_driver_image;
  ym2612_reset(s.ym);
  psg_reset(s.psg);
  if (s.mixer_ready) audio_mixer_reset(&s.mixer);
  s.hash = 0xcbf29ce484222325ull;
  memset(&s.stats, 0, sizeof s.stats);
  s.event_count = 0;
  s.last_m68k_time = 0;
  s.log_frame = 0;
}

void sound_bus_request(int requested, int64_t now)
{
  requested = requested != 0;
  if (requested == s.requested) return;
  if (requested) {
    z80_advance(now);
    s.requested = 1;
    return;
  }
  s.requested = 0;
  if (s.released) z80_start(now);
}

void sound_reset_line(int released, int64_t now)
{
  released = released != 0;
  if (released == s.released) return;
  if (!released) {
    z80_advance(now);
    s.released = 0;
    s.parked = 0;
    z80_reset(&g_z80);
    g_z80.image = &z80_driver_image;
    s.z80_base = now;
    return;
  }
  s.released = 1;
  if (!s.requested) z80_start(now);
}

int sound_bus_granted(void)
{
  return s.requested && s.released;
}

uint8_t sound_m68k_read(uint16_t zaddr, int64_t now)
{
  if (zaddr < 0x4000) return s.ram[zaddr & 0x1FFF];
  if (zaddr < 0x6000) {
    unsigned offset = zaddr & 0x1FFF;
    if (offset == 0) return ym_status(now);
    return (uint8_t)(offset < 4 ? 0x00 : 0xFF);
  }
  return 0xFF;
}

void sound_m68k_write(uint16_t zaddr, uint8_t value, int64_t now)
{
  if (zaddr < 0x4000) {
    ram_store(zaddr, value);
    return;
  }
  if (zaddr < 0x6000) {
    if ((zaddr & 0x1FFF) < 4) ym_write(zaddr & 3u, value, now, SOUND_M68K);
    return;
  }
  if (zaddr < 0x6100) bank_write(value);
}

void sound_psg_write(uint8_t value, int64_t now)
{
  psg_write_at(value, now, SOUND_M68K);
}

size_t sound_frame_end(int64_t end, int16_t *stereo_out, size_t capacity)
{
  size_t produced, n;

  z80_advance(end);
  while ((n = ym2612_run_until(s.ym, (uint64_t)end, s.fm, FM_CHUNK)) != 0)
    if (s.mixer_ready) audio_mixer_push_fm(&s.mixer, s.fm, n);
  while ((n = psg_samples_until(s.psg, (uint64_t)end)) != 0) {
    if (n > PSG_CHUNK) n = PSG_CHUNK;
    psg_run_until(s.psg, (uint64_t)end, s.psg_out, n);
    if (s.mixer_ready) audio_mixer_push_psg(&s.mixer, s.psg_out, n);
  }
  produced = s.mixer_ready ? audio_mixer_render(&s.mixer, (uint64_t)(end - s.mixed_until),
                                                stereo_out, capacity)
                           : 0;
  s.mixed_until = end;
  s.frame_start = end;

  for (size_t i = 0; i < 2 * produced; i++) {
    uint16_t v = (uint16_t)stereo_out[i];
    s.hash = (s.hash ^ (v & 0xFF)) * 0x100000001b3ull;
    s.hash = (s.hash ^ (v >> 8)) * 0x100000001b3ull;
  }
  s.stats.output_frames += produced;
  if (s.wav_open) wav_write(&s.wav, stereo_out, produced);
  if (s.log) {
    log_flush(end);
    fprintf(s.log, "frame %u %lld\n", ++s.log_frame, (long long)end);
  }
  return produced;
}

const uint8_t *sound_z80_ram(void)
{
  return s.ram;
}

uint64_t sound_output_hash(void)
{
  return s.hash;
}

void sound_get_stats(struct sound_stats *stats)
{
  *stats = s.stats;
  stats->dropped_samples = s.ym->dropped_samples + s.psg->dropped_samples;
}

int sound_log_open(const char *path)
{
  sound_log_close();
  s.log = fopen(path, "w");
  if (!s.log) return 0;
  s.event_count = 0;
  fprintf(s.log, "frame %u %lld\n", s.log_frame, (long long)s.frame_start);
  return 1;
}

void sound_log_close(void)
{
  if (!s.log) return;
  log_flush(INT64_MAX);
  fprintf(s.log, "end %lld\n", (long long)s.mixed_until);
  fclose(s.log);
  s.log = NULL;
}

int sound_wav_open(const char *path)
{
  sound_wav_close();
  s.wav_open = wav_open(&s.wav, path, SOUND_OUTPUT_RATE, 2);
  return s.wav_open;
}

void sound_wav_close(void)
{
  if (!s.wav_open) return;
  wav_close(&s.wav);
  s.wav_open = 0;
}

void sound_set_write_hook(sound_write_hook hook)
{
  s.hook = hook;
}
