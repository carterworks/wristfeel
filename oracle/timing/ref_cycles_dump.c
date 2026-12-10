/* Writes the reference's per-opcode base cost table (68000, in CPU cycles). */
#include <stdio.h>

#include "m68ki_cycles.h"

int main(int argc, char **argv)
{
  if (argc != 2) {
    fprintf(stderr, "usage: %s OUT\n", argv[0]);
    return 2;
  }
  unsigned char cycles[0x10000];
  for (unsigned op = 0; op < 0x10000; op++) cycles[op] = (unsigned char)(m68ki_cycles[op] / 7);
  FILE *f = fopen(argv[1], "wb");
  if (!f || fwrite(cycles, sizeof cycles, 1, f) != 1) {
    perror(argv[1]);
    return 1;
  }
  return fclose(f) != 0;
}
