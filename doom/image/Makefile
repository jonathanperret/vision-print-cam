# Rebuilds doom.elf, here in this folder:   make -C doom/image
# from our fork of the DOOM port, at the commit below, downloaded into build/ (about 50 MB, once per commit).
#   make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM     your own copy instead, as it is
# Needs appotech-sdk with its toolchain and TinyUSB (README.md, "Toolchain"), and Python with pyelftools (.venv is used if there).

REPO   := https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM
COMMIT := 0c312c67fe6d3206171d76abad1ef5edff9c8e6c

ROOT := $(abspath ../..)
SDK  ?= $(ROOT)/appotech-sdk
SRC  ?= $(CURDIR)/build/$(COMMIT)
OUT  := $(SRC)/firmware/build/vision-211646/card/doom.elf

.PHONY: all clean
all: $(SRC)/firmware/Makefile
	LC_ALL=C PATH="$(ROOT)/.venv/bin:$$PATH" $(MAKE) -C $(SRC)/firmware BOARD=vision-211646 SDK=$(SDK) VPC=$(ROOT) PREFIX=$(SDK)/toolchain/install
	cp $(OUT) doom.elf
	python3 $(ROOT)/tools/program_file.py thumbnail doom.elf thumbnail.png
	@echo "doom/image/doom.elf replaced; its build ID is on the line above that starts with build/: write it in README.md"

$(CURDIR)/build/$(COMMIT)/firmware/Makefile:
	rm -rf build && mkdir -p build/tmp
	git -C build/tmp init -q && git -C build/tmp fetch -q --depth 1 $(REPO) $(COMMIT) && git -C build/tmp checkout -q FETCH_HEAD
	mv build/tmp build/$(COMMIT)

clean:
	rm -rf build
