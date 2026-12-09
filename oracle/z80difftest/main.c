#include <inttypes.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "z80.h"
#include "z80_oracle.h"
#include "z80difftest.h"

#define AT 0x1000u
#define DEFAULT_STATES 500u
#define NATIVE_LOG_CAP 256
#define MAX_VARIANTS 8
#define DIFF_TEXT 8192

enum {
  K_REG = 1u << 0,
  K_DFLAG = 1u << 1,
  K_UFLAG = 1u << 2,
  K_MEM = 1u << 3,
  K_TSTATE = 1u << 4,
  K_CTRL = 1u << 5
};

struct kinds {
  unsigned long long reg, dflag, uflag, mem, tstate, ctrl;
};

struct native_log {
  char kind;
  uint16_t address;
  uint8_t value;
};

struct enc {
  unsigned id;
  uint8_t group;
  uint8_t kind;
  uint8_t length;
  int8_t disp;
  uint16_t imm;
  const char *name;
  const char *mnemonic;
  const char *klass;
  uint8_t bytes[6];
  unsigned nvariants;
  const struct z80_difftest_case *variants[MAX_VARIANTS];
  unsigned cases;
  unsigned failed;
  unsigned klass_index;
  int printed;
  struct kinds kinds;
};

struct klass_stat {
  const char *name;
  uint8_t group;
  unsigned encodings, cases, failed;
  struct kinds kinds;
};

struct check {
  unsigned kinds;
  char text[DIFF_TEXT];
  size_t used;
};

static uint8_t t_ram[65536];
static uint8_t base_mem[65536];
static struct native_log nlog[NATIVE_LOG_CAP];
static unsigned nlog_count;
static unsigned nlog_dropped;

static const struct z80_difftest_group *groups;
static const char *group_names[Z80DIFF_GROUP_COUNT];
static struct enc *encs;
static unsigned enc_count;
static struct klass_stat *classes;
static unsigned class_count;

static unsigned group_encodings[Z80DIFF_GROUP_COUNT];
static unsigned long long group_cases[Z80DIFF_GROUP_COUNT];
static unsigned long long group_failed[Z80DIFF_GROUP_COUNT];
static struct kinds group_kinds[Z80DIFF_GROUP_COUNT];

static int selected[Z80DIFF_GROUP_COUNT];
static uint64_t seed_value = 1;
static unsigned states_value = DEFAULT_STATES;
static int selftest_mode;
static FILE *failures_fp;
static const char *failures_path = "build/z80difftest/failures.txt";

static unsigned long long total_cases;
static unsigned long long total_failed;
static struct kinds total_kinds;

static void (*scenario_at_1000)(struct z80 *);
static void (*scenario_at_1001)(struct z80 *);

uint8_t z80_read8(struct z80 *z, uint16_t addr)
{
  uint8_t value = t_ram[addr];
  (void)z;
  if (nlog_count < NATIVE_LOG_CAP) {
    nlog[nlog_count].kind = 'R';
    nlog[nlog_count].address = addr;
    nlog[nlog_count].value = value;
    nlog_count++;
  } else {
    nlog_dropped++;
  }
  return value;
}

void z80_write8(struct z80 *z, uint16_t addr, uint8_t value)
{
  z80_code_write(z, addr);
  t_ram[addr] = value;
  if (nlog_count < NATIVE_LOG_CAP) {
    nlog[nlog_count].kind = 'W';
    nlog[nlog_count].address = addr;
    nlog[nlog_count].value = value;
    nlog_count++;
  } else {
    nlog_dropped++;
  }
}

uint8_t z80_in(struct z80 *z, uint16_t port)
{
  uint8_t value = (uint8_t)port;
  (void)z;
  if (nlog_count < NATIVE_LOG_CAP) {
    nlog[nlog_count].kind = 'I';
    nlog[nlog_count].address = port;
    nlog[nlog_count].value = value;
    nlog_count++;
  } else {
    nlog_dropped++;
  }
  return value;
}

void z80_out(struct z80 *z, uint16_t port, uint8_t value)
{
  (void)z;
  if (nlog_count < NATIVE_LOG_CAP) {
    nlog[nlog_count].kind = 'O';
    nlog[nlog_count].address = port;
    nlog[nlog_count].value = value;
    nlog_count++;
  } else {
    nlog_dropped++;
  }
}

uint8_t z80_int_ack(struct z80 *z)
{
  (void)z;
  return 0xFF;
}

static uint8_t oracle_port_in(uint16_t port, void *context)
{
  (void)context;
  return (uint8_t)port;
}

static void oracle_port_out(uint16_t port, uint8_t value, void *context)
{
  (void)port;
  (void)value;
  (void)context;
}

static uint64_t splitmix(uint64_t *state)
{
  uint64_t z = (*state += UINT64_C(0x9E3779B97F4A7C15));
  z = (z ^ (z >> 30)) * UINT64_C(0xBF58476D1CE4E5B9);
  z = (z ^ (z >> 27)) * UINT64_C(0x94D049BB133111EB);
  return z ^ (z >> 31);
}

static void fill_base_memory(void)
{
  uint64_t state = UINT64_C(0x123456789ABCDEF0);
  unsigned i;
  for (i = 0; i < 65536; i++)
    base_mem[i] = (uint8_t)splitmix(&state);
}

static void check_add(struct check *check, unsigned kinds, const char *fmt, ...)
{
  va_list args;
  check->kinds |= kinds;
  if (check->used < sizeof(check->text) - 1) {
    size_t room = sizeof(check->text) - check->used;
    va_start(args, fmt);
    int wrote = vsnprintf(check->text + check->used, room, fmt, args);
    va_end(args);
    if (wrote > 0) {
      check->used += (size_t)wrote;
      if (check->used >= sizeof(check->text))
        check->used = sizeof(check->text) - 1;
    }
  }
}

static const char *kind_names(unsigned kinds, char *buffer, size_t size)
{
  buffer[0] = '\0';
  const struct {
    unsigned bit;
    const char *name;
  } table[] = {
    {K_REG, "register"}, {K_DFLAG, "documented_flag"},
    {K_UFLAG, "undocumented_flag"}, {K_MEM, "memory"},
    {K_TSTATE, "tstates"}, {K_CTRL, "control"},
  };
  for (unsigned i = 0; i < sizeof(table) / sizeof(table[0]); i++) {
    if (kinds & table[i].bit) {
      if (buffer[0] != '\0')
        strncat(buffer, "+", size - strlen(buffer) - 1);
      strncat(buffer, table[i].name, size - strlen(buffer) - 1);
    }
  }
  if (buffer[0] == '\0')
    strncpy(buffer, "none", size - 1);
  return buffer;
}

static void flag_text(uint8_t f, char *buffer, size_t size)
{
  const struct {
    uint8_t bit;
    char name;
  } table[] = {
    {0x80, 'S'}, {0x40, 'Z'}, {0x20, '5'}, {0x10, 'H'},
    {0x08, '3'}, {0x04, 'P'}, {0x02, 'N'}, {0x01, 'C'},
  };
  size_t used = 0;
  buffer[0] = '\0';
  for (unsigned i = 0; i < sizeof(table) / sizeof(table[0]); i++) {
    if (f & table[i].bit) {
      if (used + 1 < size)
        buffer[used++] = table[i].name;
    }
  }
  if (used == 0 && size > 0)
    buffer[used++] = '-';
  buffer[used < size ? used : size - 1] = '\0';
}

static void append_state(char *buffer, size_t size, const char *label,
                         const z80_oracle_state *o, const struct z80 *t)
{
  char flags[16];
  flag_text(o->f, flags, sizeof flags);
  size_t used = strlen(buffer);
  snprintf(buffer + used, size - used,
           "%s A=%02X F=%02X(%s) B=%02X C=%02X D=%02X E=%02X H=%02X L=%02X\n"
           "    A'=%02X F'=%02X B'=%02X C'=%02X D'=%02X E'=%02X H'=%02X L'=%02X\n"
           "    IX=%04X IY=%04X SP=%04X PC=%04X WZ=%04X I=%02X R=%02X IFF=%d/%d IM=%d halted=%d",
           label, o->a, o->f, flags, o->b, o->c, o->d, o->e, o->h, o->l,
           o->a2, o->f2, o->b2, o->c2, o->d2, o->e2, o->h2, o->l2,
           o->ix, o->iy, o->sp, o->pc, o->wz, o->i,
           (uint8_t)((o->r & 0x7F) | o->r2), o->iff1, o->iff2, o->im,
           o->halted);
  if (t != NULL) {
    used = strlen(buffer);
    snprintf(buffer + used, size - used,
             " ei_delay=%d cycles=%" PRId64, t->ei_delay, t->cycles);
  }
  used = strlen(buffer);
  snprintf(buffer + used, size - used, "\n");
}

static void append_access(char *buffer, size_t size, const char *label,
                          const z80_oracle_log_entry *entries,
                          const struct native_log *native, unsigned count,
                          unsigned mark)
{
  size_t used = strlen(buffer);
  snprintf(buffer + used, size - used, "%s (%u)\n", label, count);
  for (unsigned i = 0; i < count && i < 16; i++) {
    char kind = native == NULL ? entries[i].kind : native[i].kind;
    uint16_t address = native == NULL ? entries[i].address : native[i].address;
    uint8_t value = native == NULL ? entries[i].value : native[i].value;
    used = strlen(buffer);
    snprintf(buffer + used, size - used, "    %s[%u] %c %04X=%02X\n",
             i == mark ? ">>" : "  ", i, kind, address, value);
  }
  if (count > 16) {
    used = strlen(buffer);
    snprintf(buffer + used, size - used, "    ... %u more\n", count - 16);
  }
}

static int is_halt_encoding(const struct z80_difftest_case *c)
{
  return c->group == Z80DIFF_GROUP_MAIN && c->length == 1 &&
         c->bytes[0] == 0x76;
}

static int io_read_quirk(const struct z80_difftest_case *c)
{
  return c->group == Z80DIFF_GROUP_ED && c->length >= 2 &&
         c->bytes[0] == 0xED &&
         (c->bytes[1] == 0xA2 || c->bytes[1] == 0xAA ||
          c->bytes[1] == 0xB2 || c->bytes[1] == 0xBA);
}

static int block_repeat_encoding(const struct z80_difftest_case *c)
{
  static const char *const names[] = {
    "ldir", "lddr", "cpir", "cpdr", "inir", "indr", "otir", "otdr",
  };
  for (unsigned i = 0; i < sizeof(names) / sizeof(names[0]); i++)
    if (strcmp(c->klass, names[i]) == 0)
      return 1;
  return 0;
}

static void poke(uint16_t address, uint8_t value, unsigned code_length)
{
  if (address >= AT && address < AT + code_length)
    return;
  t_ram[address] = value;
  z80_oracle_memory()[address] = value;
}

static void native_from_oracle(struct z80 *t, const z80_oracle_state *o)
{
  memset(t, 0, sizeof *t);
  t->a = o->a;
  t->f = o->f;
  t->b = o->b;
  t->c = o->c;
  t->d = o->d;
  t->e = o->e;
  t->h = o->h;
  t->l = o->l;
  t->a2 = o->a2;
  t->f2 = o->f2;
  t->b2 = o->b2;
  t->c2 = o->c2;
  t->d2 = o->d2;
  t->e2 = o->e2;
  t->h2 = o->h2;
  t->l2 = o->l2;
  t->ix = o->ix;
  t->iy = o->iy;
  t->sp = o->sp;
  t->pc = o->pc;
  t->i = o->i;
  t->r = (uint8_t)((o->r & 0x7F) | o->r2);
  t->iff1 = o->iff1;
  t->iff2 = o->iff2;
  t->im = o->im;
  t->halted = o->halted;
  t->ei_delay = 0;
  t->irq = 0;
  t->nmi = 0;
  t->cycles = 0;
  t->budget_end = 0;
  t->image = NULL;
  t->image_ok = 0;
  t->run = NULL;
}

static void seed_state(uint64_t *rng, z80_oracle_state *o)
{
  o->a = (uint8_t)splitmix(rng);
  o->f = (uint8_t)splitmix(rng);
  o->b = (uint8_t)splitmix(rng);
  o->c = (uint8_t)splitmix(rng);
  o->d = (uint8_t)splitmix(rng);
  o->e = (uint8_t)splitmix(rng);
  o->h = (uint8_t)splitmix(rng);
  o->l = (uint8_t)splitmix(rng);
  o->a2 = (uint8_t)splitmix(rng);
  o->f2 = (uint8_t)splitmix(rng);
  o->b2 = (uint8_t)splitmix(rng);
  o->c2 = (uint8_t)splitmix(rng);
  o->d2 = (uint8_t)splitmix(rng);
  o->e2 = (uint8_t)splitmix(rng);
  o->h2 = (uint8_t)splitmix(rng);
  o->l2 = (uint8_t)splitmix(rng);
  o->ix = (uint16_t)splitmix(rng);
  o->iy = (uint16_t)splitmix(rng);
  o->sp = (uint16_t)splitmix(rng);
  o->wz = (uint16_t)splitmix(rng);
  o->i = (uint8_t)splitmix(rng);
  o->r = (uint8_t)splitmix(rng);
  o->r2 = (splitmix(rng) & 1) ? 0x80 : 0x00;
  o->iff1 = (uint8_t)(splitmix(rng) & 1);
  o->iff2 = (uint8_t)(splitmix(rng) & 1);
  o->im = (uint8_t)(splitmix(rng) % 3);
  o->halted = 0;
  o->after_ei = 0;
  o->pc = AT;
}

static void prepare_memory(uint64_t *rng, const z80_oracle_state *o,
                           const struct z80_difftest_case *c)
{
  uint16_t hl = (uint16_t)((o->h << 8) | o->l);
  uint16_t de = (uint16_t)((o->d << 8) | o->e);
  uint16_t bc = (uint16_t)((o->b << 8) | o->c);
  uint16_t ix = (uint16_t)(o->ix + c->disp);
  uint16_t iy = (uint16_t)(o->iy + c->disp);
  uint16_t stack = o->sp;
  unsigned length = c->length;

  memcpy(t_ram, base_mem, sizeof t_ram);
  memcpy(z80_oracle_memory(), base_mem, 65536);

  poke(hl, (uint8_t)splitmix(rng), length);
  poke((uint16_t)(hl + 1), (uint8_t)splitmix(rng), length);
  poke(de, (uint8_t)splitmix(rng), length);
  poke(bc, (uint8_t)splitmix(rng), length);
  poke((uint16_t)(stack - 2), (uint8_t)splitmix(rng), length);
  poke((uint16_t)(stack - 1), (uint8_t)splitmix(rng), length);
  poke(stack, (uint8_t)splitmix(rng), length);
  poke((uint16_t)(stack + 1), (uint8_t)splitmix(rng), length);
  poke(o->ix, (uint8_t)splitmix(rng), length);
  poke(ix, (uint8_t)splitmix(rng), length);
  poke(o->iy, (uint8_t)splitmix(rng), length);
  poke(iy, (uint8_t)splitmix(rng), length);
  poke(c->imm, (uint8_t)splitmix(rng), length);
  poke((uint16_t)(c->imm + 1), (uint8_t)splitmix(rng), length);

  for (unsigned i = 0; i < length; i++) {
    t_ram[AT + i] = c->bytes[i];
    z80_oracle_memory()[AT + i] = c->bytes[i];
  }
}

static int same_access_multiset(void)
{
  size_t oracle_count = z80_oracle_log_count();
  unsigned char used[NATIVE_LOG_CAP];
  if (oracle_count != nlog_count)
    return 0;
  memset(used, 0, sizeof used);
  for (size_t i = 0; i < oracle_count; i++) {
    const z80_oracle_log_entry *entry = z80_oracle_log_at(i);
    int found = 0;
    for (unsigned j = 0; j < nlog_count; j++) {
      if (!used[j] && nlog[j].kind == entry->kind &&
          nlog[j].address == entry->address && nlog[j].value == entry->value) {
        used[j] = 1;
        found = 1;
        break;
      }
    }
    if (!found)
      return 0;
  }
  return 1;
}

static void compare_registers(const z80_oracle_state *o,
                              const struct z80 *t,
                              struct check *check)
{
#define CMP8(field)                                                          \
  do {                                                                       \
    if (o->field != t->field)                                                \
      check_add(check, K_REG, #field ": oracle=%02X native=%02X; ",         \
                o->field, t->field);                                         \
  } while (0)
#define CMP16(field)                                                         \
  do {                                                                       \
    if (o->field != t->field)                                                \
      check_add(check, K_REG, #field ": oracle=%04X native=%04X; ",         \
                o->field, t->field);                                         \
  } while (0)
  CMP8(a);
  CMP8(b);
  CMP8(c);
  CMP8(d);
  CMP8(e);
  CMP8(h);
  CMP8(l);
  CMP8(a2);
  CMP8(b2);
  CMP8(c2);
  CMP8(d2);
  CMP8(e2);
  CMP8(h2);
  CMP8(l2);
  CMP16(ix);
  CMP16(iy);
  CMP16(sp);
  CMP8(i);
  CMP8(iff1);
  CMP8(iff2);
  CMP8(im);
  CMP8(halted);
  CMP8(f2);
  {
    uint8_t oracle_r = (uint8_t)((o->r & 0x7F) | o->r2);
    if (oracle_r != t->r)
      check_add(check, K_REG, "r: oracle=%02X native=%02X; ", oracle_r, t->r);
  }
  if (o->after_ei != t->ei_delay)
    check_add(check, K_REG, "after_ei/ei_delay: oracle=%d native=%d; ",
              o->after_ei, t->ei_delay);
#undef CMP8
#undef CMP16

  if (o->f != t->f) {
    unsigned difference = (unsigned)(o->f ^ t->f);
    unsigned documented = difference & ~0x28u;
    char oracle_flags[16];
    char native_flags[16];
    flag_text(o->f, oracle_flags, sizeof oracle_flags);
    flag_text(t->f, native_flags, sizeof native_flags);
    check_add(check, documented != 0 ? K_DFLAG : K_UFLAG,
              "F: oracle=%02X(%s) native=%02X(%s) differing_bits=%02X%s; ",
              o->f, oracle_flags, t->f, native_flags, difference,
              documented == 0 ? " (only bits 3/5)" : "");
  }
}

static void run_case(struct enc *encoding,
                     const struct z80_difftest_case *c,
                     unsigned state_index,
                     struct check *check)
{
  z80_oracle_state before;
  z80_oracle_state oracle_after;
  struct z80 native;
  struct z80 native_before;
  uint64_t rng = seed_value ^
                 ((uint64_t)encoding->id * UINT64_C(0x9E3779B97F4A7C15)) ^
                 ((uint64_t)state_index * UINT64_C(0xD1B54A32D192ED03)) ^
                 UINT64_C(0xA24BAED4963EE407);
  int oracle_tstates;

  splitmix(&rng);
  memset(&before, 0, sizeof before);
  seed_state(&rng, &before);
  native_from_oracle(&native_before, &before);
  prepare_memory(&rng, &before, c);
  native = native_before;

  z80_oracle_set_state(&before);
  z80_oracle_set_irq(0);
  nlog_count = 0;
  nlog_dropped = 0;
  native.cycles = 0;
  c->run(&native);
  oracle_tstates = z80_oracle_step();
  z80_oracle_get_state(&oracle_after);

  check->kinds = 0;
  check->text[0] = '\0';
  check->used = 0;

  compare_registers(&oracle_after, &native, check);

  {
    int adjusted = oracle_tstates;
    int repeat_continues;
    uint16_t oracle_pc = oracle_after.pc;
    if (io_read_quirk(c))
      adjusted -= 4;
    repeat_continues = block_repeat_encoding(c) && adjusted == 21;
    if (is_halt_encoding(c))
      oracle_pc = (uint16_t)(oracle_pc + 1);
    if (repeat_continues)
      oracle_pc = (uint16_t)(oracle_pc + c->length);
    if (oracle_pc != native.pc)
      check_add(check, K_CTRL, "pc: oracle=%04X normalised=%04X native=%04X%s%s; ",
                oracle_after.pc, oracle_pc, native.pc,
                is_halt_encoding(c) ? " (HALT convention)" : "",
                repeat_continues ? " (block repeat back-edge)" : "");

    if (repeat_continues)
      adjusted -= 5;
    if (adjusted != (int)native.cycles)
      check_add(check, K_TSTATE,
                "tstates: oracle=%d adjusted=%d native=%" PRId64 "%s%s; ",
                oracle_tstates, adjusted, native.cycles,
                io_read_quirk(c) ? " (INI/IND +4 oracle bias)" : "",
                repeat_continues ? " (block repeat +5 oracle bias)" : "");
  }

  if (z80_oracle_log_count() != nlog_count || nlog_dropped != 0) {
    check_add(check, K_MEM, "access count: oracle=%zu native=%u; ",
              z80_oracle_log_count(), nlog_count);
  } else {
    unsigned first = 0;
    int differ = 0;
    for (unsigned i = 0; i < nlog_count; i++) {
      const z80_oracle_log_entry *entry = z80_oracle_log_at(i);
      if (entry->kind != nlog[i].kind || entry->address != nlog[i].address ||
          entry->value != nlog[i].value) {
        differ = 1;
        first = i;
        break;
      }
    }
    if (differ) {
      check_add(check, K_MEM,
                "access: first difference at %u (oracle kind=%c addr=%04X "
                "value=%02X native kind=%c addr=%04X value=%02X)%s; ",
                first, z80_oracle_log_at(first)->kind,
                z80_oracle_log_at(first)->address,
                z80_oracle_log_at(first)->value, nlog[first].kind,
                nlog[first].address, nlog[first].value,
                same_access_multiset()
                    ? " [same address/value multiset, different order]"
                    : "");
    }
  }
}

static void print_failure_example(FILE *out, struct enc *encoding,
                                  const struct z80_difftest_case *c,
                                  unsigned state_index, unsigned variant_index,
                                  const z80_oracle_state *before,
                                  const z80_oracle_state *oracle_after,
                                  const struct z80 *native_after,
                                  int oracle_tstates,
                                  const struct check *check)
{
  char body[16384];
  unsigned count = nlog_count;
  size_t oracle_count = z80_oracle_log_count();
  z80_oracle_state native_view;
  size_t used;

  memset(&native_view, 0, sizeof native_view);
  native_view.a = native_after->a;
  native_view.f = native_after->f;
  native_view.b = native_after->b;
  native_view.c = native_after->c;
  native_view.d = native_after->d;
  native_view.e = native_after->e;
  native_view.h = native_after->h;
  native_view.l = native_after->l;
  native_view.a2 = native_after->a2;
  native_view.f2 = native_after->f2;
  native_view.b2 = native_after->b2;
  native_view.c2 = native_after->c2;
  native_view.d2 = native_after->d2;
  native_view.e2 = native_after->e2;
  native_view.h2 = native_after->h2;
  native_view.l2 = native_after->l2;
  native_view.ix = native_after->ix;
  native_view.iy = native_after->iy;
  native_view.sp = native_after->sp;
  native_view.pc = native_after->pc;
  native_view.i = native_after->i;
  native_view.r = (uint8_t)(native_after->r & 0x7F);
  native_view.r2 = (uint8_t)(native_after->r & 0x80);
  native_view.iff1 = native_after->iff1;
  native_view.iff2 = native_after->iff2;
  native_view.im = native_after->im;
  native_view.halted = native_after->halted;

  body[0] = '\0';
  used = strlen(body);
  snprintf(body + used, sizeof(body) - used,
           "=== FAILURE EXAMPLE encoding=%s state=%u variant=%u\n"
           "group: %s  class: %s  kind: %s\n"
           "mnemonic: %s\nbytes:",
           encoding->name, state_index, variant_index,
           group_names[encoding->group], encoding->klass,
           encoding->kind == Z80DIFF_KIND_DRIVER ? "driver" : "documented",
           c->mnemonic);
  for (unsigned i = 0; i < c->length; i++) {
    used = strlen(body);
    snprintf(body + used, sizeof(body) - used, " %02X", c->bytes[i]);
  }
  used = strlen(body);
  snprintf(body + used, sizeof(body) - used,
           "  (length %u, seed %" PRIu64 ", states %u)\n",
           c->length, seed_value, states_value);

  append_state(body, sizeof body, "  before:", before, NULL);
  append_state(body, sizeof body, "  oracle:", oracle_after, NULL);
  append_state(body, sizeof body, "  native:", &native_view, native_after);

  used = strlen(body);
  {
    int adjusted = oracle_tstates;
    if (io_read_quirk(c))
      adjusted -= 4;
    if (block_repeat_encoding(c) && adjusted == 21)
      adjusted -= 5;
    snprintf(body + used, sizeof(body) - used,
             "  tstates: oracle=%d adjusted=%d native=%" PRId64 "\n",
             oracle_tstates, adjusted, native_after->cycles);
  }
  used = strlen(body);
  snprintf(body + used, sizeof(body) - used, "  differences: %s\n",
           kind_names(check->kinds, (char[128]){0}, 128));
  used = strlen(body);
  snprintf(body + used, sizeof(body) - used, "  detail: %s\n",
           check->text[0] ? check->text : "none");

  used = strlen(body);
  snprintf(body + used, sizeof(body) - used, "  access oracle (%zu):\n",
           oracle_count);
  for (size_t i = 0; i < oracle_count && i < 16; i++) {
    const z80_oracle_log_entry *entry = z80_oracle_log_at(i);
    used = strlen(body);
    snprintf(body + used, sizeof(body) - used, "    [%zu] %c %04X=%02X\n", i,
             entry->kind, entry->address, entry->value);
  }
  if (oracle_count > 16) {
    used = strlen(body);
    snprintf(body + used, sizeof(body) - used, "    ... %zu more\n",
             oracle_count - 16);
  }
  append_access(body, sizeof body, "  access native:", NULL, nlog, count, 0);
  fputs(body, out);
  fflush(out);
}

static int find_group(const char *name)
{
  for (unsigned i = 0; i < z80_difftest_group_count; i++)
    if (strcmp(z80_difftest_groups[i].name, name) == 0)
      return (int)z80_difftest_groups[i].group;
  return -1;
}

static void select_group(const char *name)
{
  if (strcmp(name, "all") == 0) {
    for (unsigned i = 0; i < Z80DIFF_GROUP_COUNT; i++)
      selected[i] = 1;
    return;
  }
  int id = find_group(name);
  if (id < 0) {
    fprintf(stderr, "unknown GROUP=%s\n", name);
    exit(2);
  }
  selected[id] = 1;
}

static void build_encodings(void)
{
  groups = z80_difftest_groups;
  for (unsigned i = 0; i < z80_difftest_group_count; i++)
    group_names[z80_difftest_groups[i].group] = z80_difftest_groups[i].name;

  encs = calloc(4096, sizeof *encs);
  if (encs == NULL) {
    fprintf(stderr, "out of memory\n");
    exit(2);
  }

  for (unsigned g = 0; g < z80_difftest_group_count; g++) {
    const struct z80_difftest_group *group = &groups[g];
    if (!selected[group->group])
      continue;
    for (unsigned i = 0; i < group->count; i++) {
      const struct z80_difftest_case *c = &group->cases[i];
      if (enc_count == 0 || encs[enc_count - 1].id != c->encoding_id) {
        struct enc *encoding = &encs[enc_count++];
        encoding->id = c->encoding_id;
        encoding->group = c->group;
        encoding->kind = c->kind;
        encoding->length = c->length;
        encoding->disp = c->disp;
        encoding->imm = c->imm;
        encoding->name = c->name;
        encoding->mnemonic = c->mnemonic;
        encoding->klass = c->klass;
        memcpy(encoding->bytes, c->bytes, sizeof encoding->bytes);
        group_encodings[c->group]++;
      }
      struct enc *encoding = &encs[enc_count - 1];
      if (encoding->nvariants < MAX_VARIANTS)
        encoding->variants[encoding->nvariants++] = c;
    }
  }

  classes = calloc(enc_count ? enc_count : 1, sizeof *classes);
  if (classes == NULL) {
    fprintf(stderr, "out of memory\n");
    exit(2);
  }
  for (unsigned i = 0; i < enc_count; i++) {
    struct enc *encoding = &encs[i];
    unsigned index = 0;
    for (; index < class_count; index++) {
      if (classes[index].group == encoding->group &&
          strcmp(classes[index].name, encoding->klass) == 0)
        break;
    }
    if (index == class_count) {
      classes[class_count].name = encoding->klass;
      classes[class_count].group = encoding->group;
      class_count++;
    }
    classes[index].encodings++;
    encoding->klass_index = index;
  }
}

static void print_group_report(uint8_t group)
{
  printf("group %s: encodings=%u cases=%llu failed=%llu "
         "(register=%llu documented_flag=%llu undocumented_flag=%llu "
         "memory=%llu tstates=%llu control=%llu)\n",
         group_names[group], group_encodings[group], group_cases[group],
         group_failed[group], group_kinds[group].reg,
         group_kinds[group].dflag, group_kinds[group].uflag,
         group_kinds[group].mem, group_kinds[group].tstate,
         group_kinds[group].ctrl);
}

static void print_encoding_failures(uint8_t group)
{
  for (unsigned i = 0; i < enc_count; i++) {
    struct enc *encoding = &encs[i];
    if (encoding->group != group || encoding->failed == 0)
      continue;
    char kinds[128];
    printf("FAIL encoding %s mnemonic=\"%s\" cases=%u failed=%u kinds=%s\n",
           encoding->name, encoding->mnemonic, encoding->cases,
           encoding->failed,
           kind_names((encoding->kinds.reg ? K_REG : 0) |
                      (encoding->kinds.dflag ? K_DFLAG : 0) |
                      (encoding->kinds.uflag ? K_UFLAG : 0) |
                      (encoding->kinds.mem ? K_MEM : 0) |
                      (encoding->kinds.tstate ? K_TSTATE : 0) |
                      (encoding->kinds.ctrl ? K_CTRL : 0),
                      kinds, sizeof kinds));
  }
}

static void run_group(uint8_t group)
{
  for (unsigned i = 0; i < enc_count; i++) {
    struct enc *encoding = &encs[i];
    if (encoding->group != group)
      continue;
    for (unsigned s = 0; s < states_value; s++) {
      unsigned variant_index = s % encoding->nvariants;
      const struct z80_difftest_case *c =
          encoding->variants[variant_index];
      struct check check;

      run_case(encoding, c, s, &check);
      encoding->cases++;
      classes[encoding->klass_index].cases++;
      group_cases[group]++;
      total_cases++;

      if (check.kinds != 0) {
        encoding->failed++;
        encoding->kinds.reg += (check.kinds & K_REG) ? 1 : 0;
        encoding->kinds.dflag += (check.kinds & K_DFLAG) ? 1 : 0;
        encoding->kinds.uflag += (check.kinds & K_UFLAG) ? 1 : 0;
        encoding->kinds.mem += (check.kinds & K_MEM) ? 1 : 0;
        encoding->kinds.tstate += (check.kinds & K_TSTATE) ? 1 : 0;
        encoding->kinds.ctrl += (check.kinds & K_CTRL) ? 1 : 0;
        classes[encoding->klass_index].failed++;
        classes[encoding->klass_index].kinds.reg += (check.kinds & K_REG) ? 1 : 0;
        classes[encoding->klass_index].kinds.dflag +=
            (check.kinds & K_DFLAG) ? 1 : 0;
        classes[encoding->klass_index].kinds.uflag +=
            (check.kinds & K_UFLAG) ? 1 : 0;
        classes[encoding->klass_index].kinds.mem += (check.kinds & K_MEM) ? 1 : 0;
        classes[encoding->klass_index].kinds.tstate +=
            (check.kinds & K_TSTATE) ? 1 : 0;
        classes[encoding->klass_index].kinds.ctrl +=
            (check.kinds & K_CTRL) ? 1 : 0;
        group_failed[group]++;
        group_kinds[group].reg += (check.kinds & K_REG) ? 1 : 0;
        group_kinds[group].dflag += (check.kinds & K_DFLAG) ? 1 : 0;
        group_kinds[group].uflag += (check.kinds & K_UFLAG) ? 1 : 0;
        group_kinds[group].mem += (check.kinds & K_MEM) ? 1 : 0;
        group_kinds[group].tstate += (check.kinds & K_TSTATE) ? 1 : 0;
        group_kinds[group].ctrl += (check.kinds & K_CTRL) ? 1 : 0;
        total_failed++;
        total_kinds.reg += (check.kinds & K_REG) ? 1 : 0;
        total_kinds.dflag += (check.kinds & K_DFLAG) ? 1 : 0;
        total_kinds.uflag += (check.kinds & K_UFLAG) ? 1 : 0;
        total_kinds.mem += (check.kinds & K_MEM) ? 1 : 0;
        total_kinds.tstate += (check.kinds & K_TSTATE) ? 1 : 0;
        total_kinds.ctrl += (check.kinds & K_CTRL) ? 1 : 0;

        if (!encoding->printed) {
          z80_oracle_state before;
          z80_oracle_state oracle_after;
          struct z80 native;
          uint64_t rng = seed_value ^
              ((uint64_t)encoding->id * UINT64_C(0x9E3779B97F4A7C15)) ^
              ((uint64_t)s * UINT64_C(0xD1B54A32D192ED03)) ^
              UINT64_C(0xA24BAED4963EE407);
          int oracle_tstates;

          splitmix(&rng);
          memset(&before, 0, sizeof before);
          seed_state(&rng, &before);
          native_from_oracle(&native, &before);
          prepare_memory(&rng, &before, c);
          z80_oracle_set_state(&before);
          z80_oracle_set_irq(0);
          nlog_count = 0;
          nlog_dropped = 0;
          native.cycles = 0;
          c->run(&native);
          oracle_tstates = z80_oracle_step();
          z80_oracle_get_state(&oracle_after);
          if (failures_fp != NULL)
            print_failure_example(failures_fp, encoding, c, s, variant_index,
                                  &before, &oracle_after, &native,
                                  oracle_tstates, &check);
          encoding->printed = 1;
        }
      }
    }
  }
  print_encoding_failures(group);
  print_group_report(group);
}

static const struct z80_difftest_case *find_case(const char *name)
{
  for (unsigned g = 0; g < z80_difftest_group_count; g++)
    for (unsigned i = 0; i < z80_difftest_groups[g].count; i++)
      if (strcmp(z80_difftest_groups[g].cases[i].name, name) == 0)
        return &z80_difftest_groups[g].cases[i];
  return NULL;
}

static void scenario_run(struct z80 *z)
{
  Z80_CHECK(z->pc);
  switch (z->pc) {
  case AT:
    scenario_at_1000(z);
    return;
  case AT + 1:
    scenario_at_1001(z);
    return;
  default:
    z80_trap(z, "interrupt scenario resumed at %04X", z->pc);
  }
}

static void scenario_state(struct z80 *t, const z80_oracle_state *o)
{
  native_from_oracle(t, o);
  t->image_ok = 1;
  t->run = scenario_run;
  t->cycles = 0;
}

static void scenario_nop(struct z80 *z)
{
  z80_inc_r(z, 1);
  z->pc = AT + 2;
  z->cycles += 4;
}

static int scenario_fail(const char *name, const struct check *check)
{
  char kinds[128];
  printf("FAIL interrupt %s kinds=%s detail=%s\n", name,
         kind_names(check->kinds, kinds, sizeof kinds),
         check->text[0] ? check->text : "none");
  total_failed++;
  total_kinds.reg += (check->kinds & K_REG) ? 1 : 0;
  total_kinds.dflag += (check->kinds & K_DFLAG) ? 1 : 0;
  total_kinds.uflag += (check->kinds & K_UFLAG) ? 1 : 0;
  total_kinds.mem += (check->kinds & K_MEM) ? 1 : 0;
  total_kinds.tstate += (check->kinds & K_TSTATE) ? 1 : 0;
  total_kinds.ctrl += (check->kinds & K_CTRL) ? 1 : 0;
  return 1;
}

static int scenario_pass(const char *name)
{
  printf("interrupt %s: pass\n", name);
  return 0;
}

static int interrupt_ei_delay(const struct z80_difftest_case *ei,
                              const struct z80_difftest_case *nop)
{
  struct check check;
  z80_oracle_state before;
  z80_oracle_state oracle_one;
  z80_oracle_state oracle_three;
  struct z80 native;
  int failed = 0;

  (void)nop;
  memset(&check, 0, sizeof check);
  memset(&before, 0, sizeof before);
  before.pc = AT;
  before.sp = 0x2000;
  before.iff1 = 0;
  before.iff2 = 0;
  before.im = 1;
  before.after_ei = 0;
  before.r = 0x00;
  before.r2 = 0x00;

  memset(z80_oracle_memory(), 0, 65536);
  z80_oracle_memory()[AT] = ei->bytes[0];
  z80_oracle_memory()[AT + 1] = nop->bytes[0];
  z80_oracle_set_state(&before);
  z80_oracle_set_irq(1);
  z80_oracle_step();
  z80_oracle_get_state(&oracle_one);
  z80_oracle_step();
  z80_oracle_step();
  z80_oracle_get_state(&oracle_three);

  memset(t_ram, 0, sizeof t_ram);
  t_ram[AT] = ei->bytes[0];
  t_ram[AT + 1] = nop->bytes[0];
  scenario_state(&native, &before);
  scenario_at_1000 = ei->run;
  scenario_at_1001 = scenario_nop;
  native.irq = 1;
  z80_run(&native, 1);
  if (native.pc == 0x0038) {
    check_add(&check, K_CTRL,
              "the EI instruction accepted the IRQ immediately (pc=%04X)",
              native.pc);
  }
  if (native.ei_delay != oracle_one.after_ei)
    check_add(&check, K_REG, "after EI: oracle after_ei=%d native ei_delay=%d",
              oracle_one.after_ei, native.ei_delay);
  z80_run(&native, 1);
  if (native.pc != oracle_three.pc)
    check_add(&check, K_CTRL, "pc: oracle=%04X native=%04X", oracle_three.pc,
              native.pc);
  if (native.cycles != 21)
    check_add(&check, K_TSTATE, "total cycles=%" PRId64 " want 21",
              native.cycles);
  if (native.sp != oracle_three.sp)
    check_add(&check, K_REG, "sp: oracle=%04X native=%04X", oracle_three.sp,
              native.sp);
  {
    uint8_t push_high = t_ram[(uint16_t)(before.sp - 1)];
    uint8_t push_low = t_ram[(uint16_t)(before.sp - 2)];
    if (push_high != 0x10 || push_low != 0x02)
      check_add(&check, K_MEM, "pushed return address %02X%02X want 1002",
                push_high, push_low);
  }
  if (check.kinds != 0)
    failed = scenario_fail("ei_delay_blocks_irq", &check);
  else
    failed = scenario_pass("ei_delay_blocks_irq");
  return failed;
}

static int interrupt_mode1(const struct z80_difftest_case *nop)
{
  struct check check;
  z80_oracle_state before;
  z80_oracle_state oracle_after;
  struct z80 native;
  int oracle_tstates;
  int failed;

  memset(&check, 0, sizeof check);
  memset(&before, 0, sizeof before);
  before.pc = AT;
  before.sp = 0x2000;
  before.iff1 = 1;
  before.iff2 = 1;
  before.im = 1;
  before.r = 0x12;
  before.r2 = 0x00;

  memset(z80_oracle_memory(), 0, 65536);
  z80_oracle_memory()[AT] = nop->bytes[0];
  z80_oracle_set_state(&before);
  z80_oracle_set_irq(1);
  oracle_tstates = z80_oracle_step();
  z80_oracle_get_state(&oracle_after);

  memset(t_ram, 0, sizeof t_ram);
  t_ram[AT] = nop->bytes[0];
  scenario_state(&native, &before);
  scenario_at_1000 = nop->run;
  scenario_at_1001 = nop->run;
  native.irq = 1;
  z80_run(&native, 1);

  if (oracle_tstates != 13)
    check_add(&check, K_TSTATE, "oracle cost=%d want 13", oracle_tstates);
  if (native.cycles != 13)
    check_add(&check, K_TSTATE, "native cost=%" PRId64 " want 13",
              native.cycles);
  if (native.pc != 0x0038 || oracle_after.pc != 0x0038)
    check_add(&check, K_CTRL, "pc: oracle=%04X native=%04X want 0038",
              oracle_after.pc, native.pc);
  if (native.iff1 != 0 || native.iff2 != 0)
    check_add(&check, K_REG, "iff: native=%d/%d want 0/0", native.iff1,
              native.iff2);
  if (native.sp != oracle_after.sp)
    check_add(&check, K_REG, "sp: oracle=%04X native=%04X", oracle_after.sp,
              native.sp);
  {
    uint8_t push_high = t_ram[(uint16_t)(before.sp - 1)];
    uint8_t push_low = t_ram[(uint16_t)(before.sp - 2)];
    if (push_high != 0x10 || push_low != 0x00)
      check_add(&check, K_MEM, "pushed return address %02X%02X want 1000",
                push_high, push_low);
  }
  if (check.kinds != 0)
    failed = scenario_fail("mode1_accept", &check);
  else
    failed = scenario_pass("mode1_accept");
  return failed;
}

static int interrupt_halt(const struct z80_difftest_case *halt,
                          const struct z80_difftest_case *nop)
{
  struct check check;
  z80_oracle_state before;
  z80_oracle_state oracle_halt;
  z80_oracle_state oracle_wake;
  struct z80 native;
  int failed;

  (void)nop;
  memset(&check, 0, sizeof check);
  memset(&before, 0, sizeof before);
  before.pc = AT;
  before.sp = 0x2000;
  before.iff1 = 1;
  before.iff2 = 1;
  before.im = 1;
  before.r = 0x00;
  before.r2 = 0x00;

  memset(z80_oracle_memory(), 0, 65536);
  z80_oracle_memory()[AT] = halt->bytes[0];
  z80_oracle_set_state(&before);
  z80_oracle_set_irq(0);
  z80_oracle_step();
  z80_oracle_get_state(&oracle_halt);
  z80_oracle_step();
  z80_oracle_step();
  z80_oracle_set_irq(1);
  z80_oracle_step();
  z80_oracle_get_state(&oracle_wake);

  memset(t_ram, 0, sizeof t_ram);
  t_ram[AT] = halt->bytes[0];
  scenario_state(&native, &before);
  scenario_at_1000 = halt->run;
  scenario_at_1001 = scenario_nop;
  z80_run(&native, 1);
  if (!native.halted)
    check_add(&check, K_REG, "native not halted after HALT");
  {
    uint8_t oracle_r = (uint8_t)((oracle_halt.r & 0x7F) | oracle_halt.r2);
    if (native.r != oracle_r)
      check_add(&check, K_REG, "r after HALT: oracle=%02X native=%02X",
                oracle_r, native.r);
  }
  z80_run(&native, 8);
  if (native.cycles != 12)
    check_add(&check, K_TSTATE, "halt idle cycles=%" PRId64 " want 12",
              native.cycles);
  if (!native.halted)
    check_add(&check, K_REG, "native woke without an interrupt");
  native.irq = 1;
  z80_run(&native, 1);
  if (native.pc != 0x0038 || oracle_wake.pc != 0x0038)
    check_add(&check, K_CTRL, "pc after wake: oracle=%04X native=%04X want 0038",
              oracle_wake.pc, native.pc);
  if (native.cycles != 25)
    check_add(&check, K_TSTATE, "cycles after wake=%" PRId64 " want 25",
              native.cycles);
  if (native.halted)
    check_add(&check, K_REG, "native still halted after the IRQ");
  {
    uint8_t push_high = t_ram[(uint16_t)(before.sp - 1)];
    uint8_t push_low = t_ram[(uint16_t)(before.sp - 2)];
    if (push_high != 0x10 || push_low != 0x01)
      check_add(&check, K_MEM, "wake pushed return address %02X%02X want 1001",
                push_high, push_low);
  }
  if (check.kinds != 0)
    failed = scenario_fail("halt_wakeup", &check);
  else
    failed = scenario_pass("halt_wakeup");
  return failed;
}

static void run_interrupt_tests(void)
{
  const struct z80_difftest_case *ei = find_case("main_FB");
  const struct z80_difftest_case *halt = find_case("main_76");
  const struct z80_difftest_case *nop = find_case("main_00");
  int failed = 0;

  if (ei == NULL || halt == NULL || nop == NULL) {
    printf("interrupt tests: skipped (main group functions are not linked)\n");
    return;
  }
  printf("\ninterrupt tests:\n");
  failed += interrupt_ei_delay(ei, nop);
  failed += interrupt_mode1(nop);
  failed += interrupt_halt(halt, nop);
  total_cases += 3;
  if (failed != 0)
    printf("interrupt tests: %d failed\n", failed);
  else
    printf("interrupt tests: 3 passed\n");
}

static void print_quirks(void)
{
  printf("quirks applied (identified by number in the detail lines):\n");
  printf("  [Q1] INI/IND/INIR/INDR cost 4 T more in the oracle than in the\n"
         "       documented Z80 table; the 4 T I/O-read extra is subtracted\n"
         "       from the oracle cost for ED A2/AA/B2/BA only.\n");
  printf("  [Q2] HALT leaves the oracle PC on the HALT byte; the native\n"
         "       test mode leaves it at the next address. The oracle PC is\n"
         "       normalised by +1 for the unprefixed HALT encoding only.\n");
  printf("  [Q3] The oracle keeps the 8-bit refresh counter in r and bit 7\n"
         "       in r2; the comparator uses (r & 0x7F) | r2 and seeds the\n"
         "       native r with the same architectural value. Idle HALT\n"
         "       fetches increment the oracle r but not the native one;\n"
         "       R is not compared across halt idle time.\n");
  printf("  [Q4] WZ/MEMPTR is not modelled by the translator. WZ is not\n"
         "       compared, and it is randomised, so BIT (HL)/(IX+d) F3/F5\n"
         "       differences are expected and reported as undocumented\n"
         "       flag bits.\n");
  printf("  [Q5] after_ei is compared with ei_delay for exactly the emitted\n"
         "       instruction. The one-instruction test mode has no next\n"
         "       boundary, so the interrupt-delay scenarios drive z80_run.\n");
  printf("  [Q6] The one-instruction test mode executes one iteration of a\n"
         "       repeating block instruction and stops before the repeat\n"
         "       back-edge (docs/z80_translator.md section 9). When the\n"
         "       oracle reports a repeat (adjusted cost 21) the harness\n"
         "       subtracts the 5 T back-edge and normalises the oracle PC\n"
         "       to the next instruction. Termination is compared directly.\n");
}

static void print_summary_table(void)
{
  printf("\nsummary by group:\n");
  printf("  %-8s %10s %12s %10s %8s %8s %8s %8s %8s %8s\n", "group",
         "encodings", "cases", "failed", "reg", "dflag", "uflag", "mem",
         "tstate", "ctrl");
  for (unsigned g = 0; g < Z80DIFF_GROUP_COUNT; g++) {
    if (!selected[g])
      continue;
    printf("  %-8s %10u %12llu %10llu %8llu %8llu %8llu %8llu %8llu %8llu\n",
           group_names[g], group_encodings[g], group_cases[g],
           group_failed[g], group_kinds[g].reg, group_kinds[g].dflag,
           group_kinds[g].uflag, group_kinds[g].mem, group_kinds[g].tstate,
           group_kinds[g].ctrl);
  }
  printf("\nsummary by mnemonic class:\n");
  printf("  %-8s %-12s %10s %12s %10s %8s %8s %8s %8s %8s %8s\n", "group",
         "class", "encodings", "cases", "failed", "reg", "dflag", "uflag",
         "mem", "tstate", "ctrl");
  for (unsigned i = 0; i < class_count; i++) {
    struct klass_stat *k = &classes[i];
    if (!selected[k->group])
      continue;
    printf("  %-8s %-12s %10u %12u %10u %8llu %8llu %8llu %8llu %8llu %8llu\n",
           group_names[k->group], k->name, k->encodings, k->cases, k->failed,
           k->kinds.reg, k->kinds.dflag, k->kinds.uflag, k->kinds.mem,
           k->kinds.tstate, k->kinds.ctrl);
  }
}

static int parse_unsigned(const char *text, unsigned *value)
{
  char *end = NULL;
  unsigned long parsed = strtoul(text, &end, 10);
  if (end == text || *end != '\0' || parsed == 0 || parsed > 1000000)
    return 0;
  *value = (unsigned)parsed;
  return 1;
}

int main(int argc, char **argv)
{
  clock_t started = clock();
  unsigned documented_encodings = 0;
  unsigned driver_encodings = 0;
  unsigned driver_failed_encodings = 0;
  unsigned long long driver_cases = 0;
  unsigned long long driver_failed = 0;
  struct kinds driver_kinds = {0};
  int group_given = 0;

  for (unsigned i = 0; i < Z80DIFF_GROUP_COUNT; i++)
    group_names[i] = "?";

  for (int i = 1; i < argc; i++) {
    if (strcmp(argv[i], "--seed") == 0 && i + 1 < argc) {
      seed_value = strtoull(argv[++i], NULL, 10);
    } else if (strcmp(argv[i], "--states") == 0 && i + 1 < argc) {
      if (!parse_unsigned(argv[++i], &states_value)) {
        fprintf(stderr, "bad --states\n");
        return 2;
      }
    } else if (strcmp(argv[i], "--group") == 0 && i + 1 < argc) {
      char *list = argv[++i];
      char *start = list;
      group_given = 1;
      while (*start != '\0') {
        char *comma = strchr(start, ',');
        if (comma != NULL)
          *comma = '\0';
        select_group(start);
        if (comma == NULL)
          break;
        start = comma + 1;
      }
    } else if (strcmp(argv[i], "--failures") == 0 && i + 1 < argc) {
      failures_path = argv[++i];
    } else if (strcmp(argv[i], "--selftest") == 0) {
      selftest_mode = 1;
    } else {
      fprintf(stderr, "usage: %s [--seed N] [--states N] "
                      "[--group main|cb|ed|dd|fd|ddcb|fdcb|driver|all] "
                      "[--failures PATH] [--selftest]\n", argv[0]);
      return 2;
    }
  }

  if (selftest_mode) {
    if (z80_difftest_group_count != 1) {
      fprintf(stderr, "selftest tables must contain exactly one group\n");
      return 2;
    }
    selected[z80_difftest_groups[0].group] = 1;
  } else if (!group_given) {
    for (unsigned i = 0; i < Z80DIFF_GROUP_COUNT; i++)
      selected[i] = 1;
  }

  build_encodings();
  if (enc_count == 0) {
    fprintf(stderr, "no encodings selected\n");
    return 2;
  }

  fill_base_memory();
  z80_oracle_init();
  z80_oracle_set_port_in(oracle_port_in, NULL);
  z80_oracle_set_port_out(oracle_port_out, NULL);
  z80_oracle_reset();
  z80_oracle_set_irq(0);

  failures_fp = fopen(failures_path, "w");
  if (failures_fp == NULL)
    fprintf(stderr, "warning: cannot write %s\n", failures_path);
  else
    fprintf(failures_fp, "z80-difftest failures seed=%" PRIu64 " states=%u\n\n",
            seed_value, states_value);

  printf("z80 difftest\nseed: %" PRIu64 "\nstates: %u\n", seed_value,
         states_value);
  if (!selftest_mode)
    print_quirks();

  for (unsigned g = 0; g < z80_difftest_group_count; g++) {
    uint8_t id = groups[g].group;
    if (!selected[id])
      continue;
    run_group(id);
  }

  if (!selftest_mode && selected[Z80DIFF_GROUP_MAIN])
    run_interrupt_tests();

  for (unsigned i = 0; i < enc_count; i++) {
    struct enc *encoding = &encs[i];
    if (encoding->kind == Z80DIFF_KIND_DRIVER) {
      driver_encodings++;
      driver_cases += encoding->cases;
      if (encoding->failed != 0) {
        driver_failed_encodings++;
        driver_failed += encoding->failed;
        driver_kinds.reg += encoding->kinds.reg ? 1 : 0;
        driver_kinds.dflag += encoding->kinds.dflag ? 1 : 0;
        driver_kinds.uflag += encoding->kinds.uflag ? 1 : 0;
        driver_kinds.mem += encoding->kinds.mem ? 1 : 0;
        driver_kinds.tstate += encoding->kinds.tstate ? 1 : 0;
        driver_kinds.ctrl += encoding->kinds.ctrl ? 1 : 0;
      }
    } else {
      documented_encodings++;
    }
  }

  if (selected[Z80DIFF_GROUP_DRIVER])
    printf("driver instructions: %u distinct encodings, failed %u\n",
           driver_encodings, driver_failed_encodings);
  else
    printf("driver instructions: skipped (GROUP selection)\n");
  printf("driver cases: %llu failed=%llu\n", driver_cases, driver_failed);

  print_summary_table();

  {
    char kinds[256];
    unsigned kind_mask = (total_kinds.reg ? K_REG : 0) |
                         (total_kinds.dflag ? K_DFLAG : 0) |
                         (total_kinds.uflag ? K_UFLAG : 0) |
                         (total_kinds.mem ? K_MEM : 0) |
                         (total_kinds.tstate ? K_TSTATE : 0) |
                         (total_kinds.ctrl ? K_CTRL : 0);
    double seconds = (double)(clock() - started) / CLOCKS_PER_SEC;
    printf("\nrun time: %.2f s\n", seconds);
    if (total_failed == 0)
      printf("PASS: z80-difftest encodings=%u cases=%llu failed=0\n",
             documented_encodings, total_cases);
    else
      printf("FAIL: z80-difftest encodings=%u cases=%llu failed=%llu (%s: "
             "register=%llu documented_flag=%llu undocumented_flag=%llu "
             "memory=%llu tstates=%llu control=%llu)\n",
             documented_encodings, total_cases, total_failed,
             kind_names(kind_mask, kinds, sizeof kinds),
             total_kinds.reg, total_kinds.dflag, total_kinds.uflag,
             total_kinds.mem, total_kinds.tstate, total_kinds.ctrl);
  }

  if (failures_fp != NULL)
    fclose(failures_fp);
  return total_failed == 0 ? 0 : 1;
}
