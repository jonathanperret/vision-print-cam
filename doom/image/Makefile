# Builds build/doom.elf and build/doom.wad:   make -C doom/image
# from our fork of the DOOM port, written in C, and rust-sdk/doom-platform here, all that the game stands on. The fork, and the C compiler with its
# C library, are downloaded into build/, once, at the commit and checksum below. Nothing else in this repository uses them.
#   make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM     your own copy instead, as it is (PREFIX=: the same for the compiler)
# The C compiler is published for macOS on Apple Silicon (with Homebrew's gmp mpfr libmpc isl zstd) and for Linux on x86-64 and arm64 (with
# libgmp10 libmpfr6 libmpc3 libisl23 libzstd1); elsewhere `tools/build-toolchain.sh FOLDER binutils cc` builds it, for PREFIX=FOLDER/install.
# `cargo vpc setup` once, for the Rust compiler.

GITHUB     := https://github.com/jonathanperret
COMMIT     := b7da8d27561ea73f21a9b9375dd400c0af62f8b2
# The C compiler: a release of .github/workflows/rust-toolchain.yml, and its archives' checksums (SHA256SUMS there).
RELEASE    := https://github.com/jonathanperret/vision-print-cam/releases/download/toolchain-RELEASE
SHA256_macos-arm64 := SUM_macos-arm64
SHA256_linux-x64   := SUM_linux-x64
SHA256_linux-arm64 := SUM_linux-arm64
UNAME      := $(shell uname -s)-$(shell uname -m)
SYSTEM     := $(strip $(if $(filter Darwin-arm64,$(UNAME)),macos-arm64) $(if $(filter Linux-x86_64,$(UNAME)),linux-x64) $(if $(filter Linux-aarch64,$(UNAME)),linux-arm64))
COMPILER   := $(RELEASE)/or1k-appotech-elf-$(SYSTEM).tar.gz

ROOT   := $(abspath ../..)
BUILD  := $(CURDIR)/build
SRC    ?= $(BUILD)/$(COMMIT)
PREFIX ?= $(BUILD)/install

.PHONY: all clean
all: $(SRC)/firmware/Makefile $(PREFIX)/bin/or1k-appotech-elf-gcc
	$(MAKE) -C $(SRC)/firmware VPC=$(ROOT) PREFIX=$(PREFIX) THUMBNAIL=$(CURDIR)/thumbnail.png
	cp $(SRC)/firmware/build/doom.elf $(SRC)/firmware/build/doom.wad $(BUILD)/
	@echo "made: doom/image/build/doom.elf and doom.wad"

$(BUILD)/$(COMMIT)/firmware/Makefile:
	rm -rf $(BUILD)/$(COMMIT) $(BUILD)/$(COMMIT).new && mkdir -p $(BUILD)/$(COMMIT).new && git -C $(BUILD)/$(COMMIT).new init -q
	git -C $(BUILD)/$(COMMIT).new fetch -q --depth 1 $(GITHUB)/Action_Digital_Kids_Camera_DOOM $(COMMIT)
	git -C $(BUILD)/$(COMMIT).new checkout -q FETCH_HEAD
	mv $(BUILD)/$(COMMIT).new $(BUILD)/$(COMMIT)

$(BUILD)/install/bin/or1k-appotech-elf-gcc:
	@[ -n "$(SYSTEM)" ] || { echo "no C compiler is published for this system: see the top of doom/image/Makefile"; exit 1; }
	mkdir -p $(BUILD) && curl -fL --retry 3 -o $(BUILD)/compiler.tar.gz $(COMPILER)
	echo "$(SHA256_$(SYSTEM))  $(BUILD)/compiler.tar.gz" | shasum -a 256 -c
	tar -xzmf $(BUILD)/compiler.tar.gz -C $(BUILD) && rm $(BUILD)/compiler.tar.gz

clean:
	rm -rf build
