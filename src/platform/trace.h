#ifndef TRACE_H
#define TRACE_H

#include <stdint.h>
#include <stdio.h>
#include <string.h>

struct trace {
  FILE *hash_file;
  FILE *dump_file;
  uint64_t dump_from, dump_count;
  uint64_t index;
  uint64_t hash;
};

static inline void trace_init(struct trace *t)
{
  memset(t, 0, sizeof *t);
  t->hash = 0xcbf29ce484222325ULL;
}

static inline void trace_hash_u8(struct trace *t, uint8_t byte)
{
  t->hash ^= byte;
  t->hash *= 0x100000001b3ULL;
}

static inline void trace_hash_u32(struct trace *t, uint32_t value)
{
  for (int i = 0; i < 4; i++) trace_hash_u8(t, (uint8_t)(value >> (8 * i)));
}

static inline void trace_hash_u16(struct trace *t, uint16_t value)
{
  for (int i = 0; i < 2; i++) trace_hash_u8(t, (uint8_t)(value >> (8 * i)));
}

static inline void trace_step(struct trace *t, uint32_t pc, const uint32_t d[8],
                              const uint32_t a[8], uint16_t sr)
{
  if (t->dump_file && t->index >= t->dump_from && t->index < t->dump_from + t->dump_count) {
    fprintf(t->dump_file, "%llu %06X %04X", (unsigned long long)t->index, pc, sr);
    for (int i = 0; i < 8; i++) fprintf(t->dump_file, " %08X", d[i]);
    for (int i = 0; i < 8; i++) fprintf(t->dump_file, " %08X", a[i]);
    fputc('\n', t->dump_file);
  }
  trace_hash_u32(t, pc);
  for (int i = 0; i < 8; i++) trace_hash_u32(t, d[i]);
  for (int i = 0; i < 8; i++) trace_hash_u32(t, a[i]);
  trace_hash_u16(t, sr);
  t->index++;
  if (t->hash_file && t->index % 65536 == 0)
    fprintf(t->hash_file, "%llu %016llx\n", (unsigned long long)(t->index / 65536 - 1),
            (unsigned long long)t->hash);
}

static inline void trace_close(struct trace *t)
{
  if (t->hash_file) {
    fprintf(t->hash_file, "end %llu %016llx\n", (unsigned long long)t->index,
            (unsigned long long)t->hash);
    fclose(t->hash_file);
    t->hash_file = NULL;
  }
  if (t->dump_file) {
    fclose(t->dump_file);
    t->dump_file = NULL;
  }
}

#endif
