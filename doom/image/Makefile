# Rebuilds doom.elf, here in this folder:   make -C doom/image
# from our fork of the DOOM port, written in C, with the C library and the C compiler it was made for: all are downloaded into build/, once, at
# the commits and checksums below. Nothing else in this repository uses them.
#   make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM     your own copy instead, as it is (SDK=, PREFIX=: the same for the others)
# macOS on Apple Silicon, with Homebrew's gmp mpfr libmpc isl zstd, and Python with pyelftools (.venv is used if there).

GITHUB     := https://github.com/jonathanperret
COMMIT     := 51473b56c6404c13fa8f9e64948afadc22e39cb3
SDK_COMMIT := c7cf28290fe3c187b5fe88e49c90e48ccd6cc406
COMPILER   := $(GITHUB)/vision-print-cam/releases/download/toolchain-20261221-c2d557d/or1k-appotech-elf-macos-arm64.tar.gz
COMPILER_SHA256 := 9c12ee96c19a8d4dfe348c02bb121885603effeb7c38c8f509f498eabfd37c18

ROOT   := $(abspath ../..)
BUILD  := $(CURDIR)/build
SRC    ?= $(BUILD)/$(COMMIT)
SDK    ?= $(BUILD)/appotech-sdk-$(SDK_COMMIT)
PREFIX ?= $(BUILD)/install
OUT    := $(SRC)/firmware/build/vision-211646/card/doom.elf

.PHONY: all clean
all: $(SRC)/firmware/Makefile $(SDK)/third_party/tinyusb/src/tusb.h $(PREFIX)/bin/or1k-appotech-elf-gcc
	LC_ALL=C PATH="$(ROOT)/.venv/bin:$$PATH" $(MAKE) -C $(SRC)/firmware BOARD=vision-211646 SDK=$(SDK) VPC=$(ROOT) PREFIX=$(PREFIX)
	cp $(OUT) doom.elf
	python3 $(ROOT)/tools/program_file.py thumbnail doom.elf thumbnail.png
	@echo "doom/image/doom.elf replaced; its build ID is on the line above that starts with build/: write it in README.md"

# FOLDER, REPOSITORY, COMMIT
fetch = rm -rf $(1) $(1).new && mkdir -p $(1).new && git -C $(1).new init -q && \
	git -C $(1).new fetch -q --depth 1 $(GITHUB)/$(2) $(3) && git -C $(1).new checkout -q FETCH_HEAD

$(BUILD)/$(COMMIT)/firmware/Makefile:
	$(call fetch,$(BUILD)/$(COMMIT),Action_Digital_Kids_Camera_DOOM,$(COMMIT))
	mv $(BUILD)/$(COMMIT).new $(BUILD)/$(COMMIT)

$(BUILD)/appotech-sdk-$(SDK_COMMIT)/third_party/tinyusb/src/tusb.h:
	$(call fetch,$(BUILD)/appotech-sdk-$(SDK_COMMIT),appotech-sdk,$(SDK_COMMIT))
	git -C $(BUILD)/appotech-sdk-$(SDK_COMMIT).new submodule update -q --init --depth 1 third_party/tinyusb
	mv $(BUILD)/appotech-sdk-$(SDK_COMMIT).new $(BUILD)/appotech-sdk-$(SDK_COMMIT)

$(BUILD)/install/bin/or1k-appotech-elf-gcc:
	mkdir -p $(BUILD) && curl -fL --retry 3 -o $(BUILD)/compiler.tar.gz $(COMPILER)
	echo "$(COMPILER_SHA256)  $(BUILD)/compiler.tar.gz" | shasum -a 256 -c
	tar -xzmf $(BUILD)/compiler.tar.gz -C $(BUILD) && rm $(BUILD)/compiler.tar.gz

clean:
	rm -rf build
