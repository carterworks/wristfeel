.SECONDEXPANSION:

$(BUILD)/oracle/m68k_dasm: oracle/m68k/dasm_file.c $$(MUSASHI_OBJS)
	@mkdir -p $(dir $@)
	$(CC) $(MUSASHI_CFLAGS) $(MUSASHI_INC) $^ -lm -o $@

.PHONY: oracle-dasm
oracle-dasm: $(BUILD)/oracle/m68k_dasm
oracle: $(BUILD)/oracle/m68k_dasm
