# Rebuilds doom.elf and doom.wad, here in this folder:   make -C doom/image
# from our fork of the DOOM port, written in C, and rust-sdk/doom-platform here, all that the game stands on. The fork, and the C compiler with its
# C library, are downloaded into build/, once, at the commit and checksum below. Nothing else in this repository uses them.
#   make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM     your own copy instead, as it is (PREFIX=: the same for the compiler)
# macOS on Apple Silicon, with Homebrew's gmp mpfr libmpc isl zstd; `cargo vpc setup` once, for the Rust compiler.

GITHUB     := https://github.com/jonathanperret
COMMIT     := f1c80cc140a5aa88a272d0a91e815efc53c2ad16
COMPILER   := https://github.com/jonathanperret/vision-print-cam/releases/download/toolchain-20261221-c2d557d/or1k-appotech-elf-macos-arm64.tar.gz
COMPILER_SHA256 := 9c12ee96c19a8d4dfe348c02bb121885603effeb7c38c8f509f498eabfd37c18

ROOT   := $(abspath ../..)
BUILD  := $(CURDIR)/build
SRC    ?= $(BUILD)/$(COMMIT)
PREFIX ?= $(BUILD)/install

.PHONY: all clean
all: $(SRC)/firmware/Makefile $(PREFIX)/bin/or1k-appotech-elf-gcc
	$(MAKE) -C $(SRC)/firmware VPC=$(ROOT) PREFIX=$(PREFIX) THUMBNAIL=$(CURDIR)/thumbnail.png
	cp $(SRC)/firmware/build/doom.elf $(SRC)/firmware/build/doom.wad .
	@echo "doom/image/doom.elf and doom.wad replaced; its build ID is on the line above that starts with build/: write it in README.md"

$(BUILD)/$(COMMIT)/firmware/Makefile:
	rm -rf $(BUILD)/$(COMMIT) $(BUILD)/$(COMMIT).new && mkdir -p $(BUILD)/$(COMMIT).new && git -C $(BUILD)/$(COMMIT).new init -q
	git -C $(BUILD)/$(COMMIT).new fetch -q --depth 1 $(GITHUB)/Action_Digital_Kids_Camera_DOOM $(COMMIT)
	git -C $(BUILD)/$(COMMIT).new checkout -q FETCH_HEAD
	# POWER held 2 s ends it, as in our other programs; the fork has 3 (until it is changed there)
	sed -i '' 's/\(BOARD_POWER_OFF_MS  *\)3000u/\12000u/' $(BUILD)/$(COMMIT).new/firmware/boards/vision-211646/doom_board.h
	grep -q 'BOARD_POWER_OFF_MS  *2000u' $(BUILD)/$(COMMIT).new/firmware/boards/vision-211646/doom_board.h
	mv $(BUILD)/$(COMMIT).new $(BUILD)/$(COMMIT)

$(BUILD)/install/bin/or1k-appotech-elf-gcc:
	mkdir -p $(BUILD) && curl -fL --retry 3 -o $(BUILD)/compiler.tar.gz $(COMPILER)
	echo "$(COMPILER_SHA256)  $(BUILD)/compiler.tar.gz" | shasum -a 256 -c
	tar -xzmf $(BUILD)/compiler.tar.gz -C $(BUILD) && rm $(BUILD)/compiler.tar.gz

clean:
	rm -rf build
