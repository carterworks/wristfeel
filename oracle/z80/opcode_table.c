#include <stdio.h>
#include <string.h>

#include "z80_oracle.h"

enum
{
  GROUP_OP,
  GROUP_CB,
  GROUP_ED,
  GROUP_DD,
  GROUP_FD,
  GROUP_DDCB,
  GROUP_FDCB,
  GROUP_COUNT
};

static const char *const group_names[GROUP_COUNT] = {
  "op", "cb", "ed", "dd", "fd", "ddcb", "fdcb"
};

static char classes[GROUP_COUNT][256];

static void fill(char *table, int first, int last, char value)
{
  int i;
  for (i = first; i <= last; i++)
    table[i] = value;
}

static void mark(char *table, const unsigned char *list, int count, char value)
{
  int i;
  for (i = 0; i < count; i++)
    table[list[i]] = value;
}

static const unsigned char ed_documented[] = {
  0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
  0x48, 0x49, 0x4A, 0x4B, 0x4D, 0x4F,
  0x50, 0x51, 0x52, 0x53, 0x56, 0x57,
  0x58, 0x59, 0x5A, 0x5B, 0x5E, 0x5F,
  0x60, 0x61, 0x62, 0x63, 0x67,
  0x68, 0x69, 0x6A, 0x6B, 0x6F,
  0x72, 0x73,
  0x78, 0x79, 0x7A, 0x7B,
  0xA0, 0xA1, 0xA2, 0xA3, 0xA8, 0xA9, 0xAA, 0xAB,
  0xB0, 0xB1, 0xB2, 0xB3, 0xB8, 0xB9, 0xBA, 0xBB
};

static const unsigned char ed_undocumented[] = {
  0x4C, 0x4E, 0x54, 0x55, 0x5C, 0x5D, 0x64, 0x65,
  0x66, 0x6C, 0x6D, 0x6E, 0x70, 0x71, 0x74, 0x75,
  0x76, 0x7C, 0x7D, 0x7E
};

static const unsigned char xy_documented[] = {
  0x09, 0x19, 0x21, 0x22, 0x23, 0x29, 0x2A, 0x2B,
  0x34, 0x35, 0x36, 0x39,
  0x46, 0x4E, 0x56, 0x5E, 0x66, 0x6E, 0x7E,
  0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x77,
  0xCB, 0xE1, 0xE3, 0xE5, 0xE9, 0xF9
};

static void build_classes(void)
{
  int i;

  fill(classes[GROUP_OP], 0, 255, 'D');

  fill(classes[GROUP_CB], 0, 255, 'D');
  fill(classes[GROUP_CB], 0x30, 0x37, 'U');

  fill(classes[GROUP_ED], 0, 255, 'I');
  mark(classes[GROUP_ED], ed_documented,
       (int)(sizeof(ed_documented) / sizeof(ed_documented[0])), 'D');
  mark(classes[GROUP_ED], ed_undocumented,
       (int)(sizeof(ed_undocumented) / sizeof(ed_undocumented[0])), 'U');

  fill(classes[GROUP_DD], 0, 255, 'U');
  fill(classes[GROUP_FD], 0, 255, 'U');
  mark(classes[GROUP_DD], xy_documented,
       (int)(sizeof(xy_documented) / sizeof(xy_documented[0])), 'D');
  mark(classes[GROUP_FD], xy_documented,
       (int)(sizeof(xy_documented) / sizeof(xy_documented[0])), 'D');

  fill(classes[GROUP_DDCB], 0, 255, 'U');
  fill(classes[GROUP_FDCB], 0, 255, 'U');
  for (i = 0; i < 256; i++)
  {
    if ((i & 7) == 6)
    {
      classes[GROUP_DDCB][i] = 'D';
      classes[GROUP_FDCB][i] = 'D';
    }
  }
  classes[GROUP_DDCB][0x36] = 'U';
  classes[GROUP_FDCB][0x36] = 'U';
}

static void base_state(z80_oracle_state *state)
{
  memset(state, 0, sizeof(*state));
  state->pc = 0x1000;
  state->sp = 0x2000;
  state->c = 0x02;
  state->d = 0x31;
  state->h = 0x30;
  state->ix = 0x3200;
  state->iy = 0x3400;
  state->im = 1;
}

static void alternate_state(z80_oracle_state *state)
{
  base_state(state);
  state->c = 0x01;
  state->e = 0x02;
  state->l = 0x02;
  state->ix = 0x3202;
  state->iy = 0x3402;
  state->f = 0xFF;
}

static void counter_state(z80_oracle_state *state)
{
  base_state(state);
  state->b = 0x01;
  state->c = 0x01;
  state->f = 0xFF;
}

static int build_bytes(int group, int opcode, unsigned char *out)
{
  switch (group)
  {
    case GROUP_OP:
      out[0] = (unsigned char)opcode;
      out[1] = 0x05;
      out[2] = 0x42;
      out[3] = 0x30;
      return 4;
    case GROUP_CB:
      out[0] = 0xCB;
      out[1] = (unsigned char)opcode;
      return 2;
    case GROUP_ED:
      out[0] = 0xED;
      out[1] = (unsigned char)opcode;
      out[2] = 0x00;
      out[3] = 0x30;
      return 4;
    case GROUP_DD:
    case GROUP_FD:
      out[0] = group == GROUP_DD ? 0xDD : 0xFD;
      if (opcode == 0xCB)
      {
        out[1] = 0xCB;
        out[2] = 0x05;
        out[3] = 0x06;
      }
      else
      {
        out[1] = (unsigned char)opcode;
        out[2] = 0x05;
        out[3] = 0x42;
      }
      return 4;
    case GROUP_DDCB:
    case GROUP_FDCB:
      out[0] = group == GROUP_DDCB ? 0xDD : 0xFD;
      out[1] = 0xCB;
      out[2] = 0x05;
      out[3] = (unsigned char)opcode;
      return 4;
    default:
      return 0;
  }
}

static int run_once(const z80_oracle_state *state, const unsigned char *bytes, int count)
{
  uint8_t *memory;
  z80_oracle_set_state(state);
  z80_oracle_set_irq(0);
  memory = z80_oracle_memory();
  memset(memory, 0, 0x10000);
  memcpy(memory + state->pc, bytes, (size_t)count);
  return z80_oracle_step();
}

static int summarize(int group, char value)
{
  int i;
  int count = 0;
  for (i = 0; i < 256; i++)
    if (classes[group][i] == value)
      count++;
  return count;
}

int main(void)
{
  int group;
  int opcode;
  long total = 0;

  z80_oracle_init();
  build_classes();

  printf("# z80 oracle opcode table\n");
  printf("# source: %s/core/z80/z80.c via oracle/z80/z80_oracle.c\n", "$GPGX_SRC");
  printf("# cycles are plain T-states; the core counts master clocks, 15 per T-state\n");
  printf("# tstates: state A (F=00, BC=0202, IX=3200, IY=3400)\n");
  printf("# alt: first differing value from state B (F=FF, BC=0100) or state C (B=01, BC=0101)\n");
  printf("# for conditional instructions alt is the other branch; for block repeats it is\n");
  printf("# the final iteration (counter reaches 0)\n");
  printf("# class: D documented, U undocumented but implemented, I illegal/no-op\n");
  printf("group opcode tstates alt class\n");

  for (group = 0; group < GROUP_COUNT; group++)
  {
    for (opcode = 0; opcode < 256; opcode++)
    {
      unsigned char bytes[4];
      z80_oracle_state state;
      int count = build_bytes(group, opcode, bytes);
      int tstates;
      int alternate;

      base_state(&state);
      tstates = run_once(&state, bytes, count);
      alternate_state(&state);
      alternate = run_once(&state, bytes, count);
      if (alternate == tstates)
      {
        counter_state(&state);
        alternate = run_once(&state, bytes, count);
      }
      if (alternate == tstates)
        alternate = 0;

      printf("%s %02X %d %d %c\n", group_names[group], opcode, tstates, alternate,
             classes[group][opcode]);
      total++;
    }
  }

  for (group = 0; group < GROUP_COUNT; group++)
    printf("summary %s documented=%d undocumented=%d invalid=%d\n", group_names[group],
           summarize(group, 'D'), summarize(group, 'U'), summarize(group, 'I'));
  printf("summary total opcodes=%ld\n", total);
  return 0;
}
