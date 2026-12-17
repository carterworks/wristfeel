#include "trap_report.h"

#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "names.h"
#include "session.h"
#include "trap_log.h"

#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#ifndef TRAP_REPORT_BUILD
#define TRAP_REPORT_BUILD "unknown (no build-id.txt beside the binary)"
#endif
#ifndef TRAP_REPORT_DB_EDGES
#define TRAP_REPORT_DB_EDGES -1
#endif

enum { STACK_LONGWORDS = 8 };

static const char *replayed_movie;
static const char *run_directory;

static int with_suffix(char *path, size_t size, const char *base, const char *drop, const char *add)
{
  size_t length = strlen(base);
  size_t drop_length = strlen(drop);

  while (length > 1 && base[length - 1] == '/') length--;
  if (length >= drop_length && !strncmp(base + length - drop_length, drop, drop_length))
    length -= drop_length;
  return snprintf(path, size, "%.*s%s", (int)length, base, add) < (int)size;
}

static int choose_path(char *path, size_t size)
{
  const char *session = session_movie_path();
  char directory[PATH_MAX];
  char stamp[32];
  time_t now = time(NULL);
  struct tm local;

  if (session) return with_suffix(path, size, session, ".movie", ".trap");
  if (run_directory) return with_suffix(path, size, run_directory, "", ".trap");
  if (!session_binary_directory(directory, sizeof directory, "traps")) return 0;
  mkdir(directory, 0755);
  session_keep_newest(directory, ".trap");
  localtime_r(&now, &local);
  strftime(stamp, sizeof stamp, "%Y%m%d-%H%M%S", &local);
  return snprintf(path, size, "%s/%s-%ld.trap", directory, stamp, (long)getpid()) < (int)size;
}

static uint32_t ram_long(uint32_t address)
{
  return (uint32_t)ram[address & 0xFFFF] << 24 | (uint32_t)ram[(address + 1) & 0xFFFF] << 16
         | (uint32_t)ram[(address + 2) & 0xFFFF] << 8 | ram[(address + 3) & 0xFFFF];
}

static void write_movie_line(FILE *f)
{
  const char *session = session_movie_path();
  char absolute[PATH_MAX];

  if (session) {
    fprintf(f, "session: %s\n", realpath(session, absolute) ? absolute : session);
    fprintf(f, "movie kind: inputs recorded by this run\n");
  } else if (replayed_movie) {
    fprintf(f, "session: %s\n", realpath(replayed_movie, absolute) ? absolute : replayed_movie);
    fprintf(f, "movie kind: the --movie this run replayed\n");
  } else {
    fprintf(f, "session: none\n");
    fprintf(f, "movie kind: none (no movie and no session)\n");
  }
}

static void write_cpu(FILE *f, struct cpu *c)
{
  fprintf(f, "registers:\n  pc %06X  sr %04X\n ", c->pc & 0xFFFFFFu, m68k_get_sr(c));
  for (int i = 0; i < 8; i++) fprintf(f, " d%d %08X", i, c->d[i]);
  fprintf(f, "\n ");
  for (int i = 0; i < 8; i++) fprintf(f, " a%d %08X", i, c->a[i]);
  fprintf(f, "\n");
  if ((c->a[7] & 0xFFFFFFu) >= 0xE00000u) {
    fprintf(f, "stack (%d longwords from a7, raw: return addresses are among them):\n ", STACK_LONGWORDS);
    for (int i = 0; i < STACK_LONGWORDS; i++)
      fprintf(f, " %06X:%08X", (c->a[7] + 4u * (unsigned)i) & 0xFFFFFFu, ram_long(c->a[7] + 4u * (unsigned)i));
    fprintf(f, "\n");
  }
}

static void write_transfers(FILE *f)
{
  unsigned count = m68k_transfer_count < M68K_TRANSFERS ? m68k_transfer_count : M68K_TRANSFERS;

  fprintf(f, "transfers (the last %u indirect transfers through m68k_jump, oldest first; %u in this run):\n",
          count, m68k_transfer_count);
  for (unsigned i = m68k_transfer_count - count; i != m68k_transfer_count; i++) {
    const struct m68k_transfer *t = &m68k_transfers[i % M68K_TRANSFERS];
    fprintf(f, "  %c %06X -> %06X\n", t->kind, t->from, t->to);
  }
}

static const char *side_identity(const char *binary, char *buffer, size_t size)
{
#ifdef __EMSCRIPTEN__
  (void)binary;
  (void)buffer;
  (void)size;
  return TRAP_REPORT_BUILD;
#else
  const char *slash = binary ? strrchr(binary, '/') : NULL;
  FILE *f;

  if (!slash || (size_t)(slash - binary) + sizeof "/build-id.txt" > size) return TRAP_REPORT_BUILD;
  snprintf(buffer, size, "%.*s/build-id.txt", (int)(slash - binary), binary);
  f = fopen(buffer, "r");
  if (!f) return TRAP_REPORT_BUILD;
  if (!fgets(buffer, (int)size, f)) {
    fclose(f);
    return TRAP_REPORT_BUILD;
  }
  fclose(f);
  buffer[strcspn(buffer, "\r\n")] = 0;
  return buffer[0] ? buffer : TRAP_REPORT_BUILD;
#endif
}

static void write_report(struct cpu *c, const char *line)
{
  char path[PATH_MAX];
  char binary[PATH_MAX];
  char identity[PATH_MAX];
  ssize_t binary_length = readlink("/proc/self/exe", binary, sizeof binary - 1);
  FILE *f;

  if (!choose_path(path, sizeof path)) {
    fprintf(stderr, "ristar: no trap report: no place to write it\n");
    return;
  }
  f = fopen(path, "w");
  if (!f) {
    fprintf(stderr, "ristar: no trap report: cannot write %s: %s\n", path, strerror(errno));
    return;
  }
  binary[binary_length > 0 ? binary_length : 0] = 0;

  fprintf(f, "# ristar trap report\n");
  fprintf(f, "trap: %s\n", line);
  if (c && !strncmp(line, "UNKNOWN TARGET ", 15)) {
    fprintf(f, "site: %06X\n", c->jump_from & 0xFFFFFFu);
    fprintf(f, "target: %06X\n", c->pc & 0xFFFFFFu);
    fprintf(f, "kind: %c\n", c->jump_kind);
  } else {
    fprintf(f, "site: %06X\n", c ? c->insn_pc & 0xFFFFFFu : 0);
    fprintf(f, "target: none\n");
    fprintf(f, "kind: none\n");
  }
  fprintf(f, "frame: %u\n", hw_frame);
  write_movie_line(f);
  fprintf(f, "binary: %s\n", binary[0] ? binary : "unknown");
  fprintf(f, "build: %s\n", side_identity(binary, identity, sizeof identity));
  fprintf(f, "functions: %u\n", m68k_functab_len);
  fprintf(f, "db edges: %d\n", TRAP_REPORT_DB_EDGES);
  fprintf(f, "scene: scene_id %06X=%02X scene_act %06X=%02X scene_loaded_id %06X=%02X\n",
          scene_id, ram[scene_id & 0xFFFF], scene_act, ram[scene_act & 0xFFFF],
          scene_loaded_id, ram[scene_loaded_id & 0xFFFF]);
  if (c) write_cpu(f, c);
  write_transfers(f);
  if (fclose(f)) {
    fprintf(stderr, "ristar: trap report %s is incomplete: %s\n", path, strerror(errno));
    return;
  }
  if (!session_note_report(path)) fprintf(stderr, "ristar: trap report written to %s\n", path);
}

void trap_report_begin(const char *movie, const char *out)
{
  replayed_movie = movie;
  run_directory = out;
  m68k_trap_hook = write_report;
}
