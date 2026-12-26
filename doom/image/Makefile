# Builds build/doom.elf, and copies the game data for it, build/doom1.wad:   make -C doom/image
# from our fork of the DOOM port, written in C, and rust-sdk/doom-platform here, all that the game stands on. The fork is downloaded into
# build/, once, at the commit below. The C compiler is the GCC of the Rust compiler, with its C library: `cargo vpc setup` once, for both
# (VPC_TOOLCHAIN=: another folder than rust-sdk/toolchain, as for `cargo vpc`).
#   make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM     your own copy instead, as it is

GITHUB     := https://github.com/jonathanperret
COMMIT     := 804eb97f2e6d72c390999c8de880f179b906dab9

ROOT   := $(abspath ../..)
BUILD  := $(CURDIR)/build
SRC    ?= $(BUILD)/$(COMMIT)
TOOLCHAIN := $(or $(VPC_TOOLCHAIN),$(ROOT)/rust-sdk/toolchain)
CC     := $(TOOLCHAIN)/gcc-install/bin/or1k-appotech-elf-gcc

.PHONY: all clean
all: $(SRC)/firmware/Makefile
	@[ -f $(TOOLCHAIN)/gcc-install/or1k-appotech-elf/lib/libc.a ] || { echo "no C library in $(TOOLCHAIN): cargo vpc setup --force gets a compiler that has it"; exit 1; }
	$(MAKE) -C $(SRC)/firmware VPC=$(ROOT) CC=$(CC) SIZE=$(TOOLCHAIN)/bin/or1k-appotech-elf-size THUMBNAIL=$(CURDIR)/thumbnail.png
	cp $(SRC)/firmware/build/doom.elf $(SRC)/wad/shareware/doom1.wad $(BUILD)/
	@echo "made: doom/image/build/doom.elf and doom1.wad"

$(BUILD)/$(COMMIT)/firmware/Makefile:
	rm -rf $(BUILD)/$(COMMIT) $(BUILD)/$(COMMIT).new && mkdir -p $(BUILD)/$(COMMIT).new && git -C $(BUILD)/$(COMMIT).new init -q
	git -C $(BUILD)/$(COMMIT).new fetch -q --depth 1 $(GITHUB)/Action_Digital_Kids_Camera_DOOM $(COMMIT)
	git -C $(BUILD)/$(COMMIT).new checkout -q FETCH_HEAD
	mv $(BUILD)/$(COMMIT).new $(BUILD)/$(COMMIT)

clean:
	rm -rf build
