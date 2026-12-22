#ifndef TRAP_REPORT_H
#define TRAP_REPORT_H

struct cpu;

void trap_report_begin(const char *movie, const char *out);
void trap_report_write(struct cpu *c, const char *line);

#endif
