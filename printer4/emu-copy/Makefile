# vpcemu (printer4 copy: VPCEMU_PAPER, VPCEMU_ADC1_AT, VPCEMU_HEAD): emulator for the Vision Print Camera 211646. `make` builds ./vpcemu (SDL2 from Homebrew if present, else headless only).
CC ?= cc
CFLAGS ?= -O3 -g -Wall -Wextra -Wno-unused-parameter
SDL_CFLAGS := $(shell pkg-config --cflags sdl2 2>/dev/null)
SDL_LIBS := $(shell pkg-config --libs sdl2 2>/dev/null)
ifneq ($(SDL_LIBS),)
CFLAGS += -DHAVE_SDL $(SDL_CFLAGS)
endif
SRC := src/main.c src/cpu.c src/soc.c src/panel.c src/png.c

vpcemu: $(SRC) src/emu.h Makefile
	$(CC) $(CFLAGS) -o $@ $(SRC) $(SDL_LIBS) -lz

clean:
	rm -rf vpcemu vpcemu.dSYM

.PHONY: clean
