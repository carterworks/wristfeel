#ifndef TRAP_REPORT_H
#define TRAP_REPORT_H

/* On a 68000 trap, write a report next to the session movie (SDL), next to
   the --out run directory, or in traps/ next to the binary, in that order;
   docs/notes/play.md "When the game stops" lists its fields. movie is the
   --movie being replayed (NULL for live input), out the --out directory. */
void trap_report_begin(const char *movie, const char *out);

#endif
