CC ?= cc
CFLAGS ?= -O2 -std=c99 -Wall -Wextra -Wpedantic
astr-tx: astr_tx.c astr.c astr.h astr_tables.h
	$(CC) $(CFLAGS) -o $@ astr_tx.c astr.c -lm
test: test.c astr.c astr.h astr_tables.h si5351.c si5351.h
	$(CC) $(CFLAGS) -fsanitize=address,undefined -o astr-test test.c astr.c si5351.c -lm && ./astr-test
clean:
	rm -rf astr-tx astr-test *.dSYM
.PHONY: test clean
