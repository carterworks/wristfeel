#include "bus.h"
#include "m68k.h"
#include "z80.h"

#include <string.h>

/* Never loaded: the web main module links against this stand-in for the game
   module, which only exists at run time, so that wasm-ld and emcc check the
   boundary. Its definitions are what the main module imports from the game
   module; the table below is what the game module imports from the main one. */

void ram_FFEA70(struct cpu *c);

const struct m68k_func m68k_functab[1];
const unsigned m68k_functab_len;
const struct z80_image z80_driver_image;

const void *const game_module_imports[] = {
    ram,
    rom,
    &rom_size,
    (const void *)io_read8,
    (const void *)io_read16,
    (const void *)io_write8,
    (const void *)io_write16,
    (const void *)m68k_sync,
    (const void *)m68k_irq_in_insn,
    (const void *)m68k_resume,
    (const void *)m68k_set_sr,
    (const void *)m68k_jump,
    (const void *)m68k_trap,
    (const void *)ram_FFEA70,
    (const void *)z80_read8,
    (const void *)z80_write8,
    (const void *)z80_untranslated,
    (const void *)memcmp,
};
