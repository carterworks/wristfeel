#ifndef ORACLE_M68K_TIMING_H
#define ORACLE_M68K_TIMING_H

/* The project's cost layer over the Musashi core: the 68000 costs of
   docs/hw/timing_spec_2.md sections 2.1-2.9, installed into the core's cycle
   table and opcode jump table after m68k_init() and m68k_set_cpu_type(68000). */
void m68k_timing_install(void);

/* Set by the instruction just executed when the reference's refresh-skip test
   of timing_spec_2.md 3.8 applies to it: its data-dependent part X in CPU
   cycles.  -1 when the instruction makes no such test.  The host resets it to
   -1 before each instruction. */
extern int m68k_timing_busy_cycles;

#endif
