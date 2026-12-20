CROSS := ../Action_Digital_Kids_Camera_DOOM/toolchain/install/bin/or1k-appotech-elf-
FLAGS := -Os -g -mappotech -fno-delayed-branch -ffreestanding -fno-builtin -fno-pic -fno-jump-tables -ffunction-sections -fdata-sections -Wall -Wextra -Werror
build/lcdprobe.bin: entry.S lcdprobe.c probe.ld Makefile
	mkdir -p build
	$(CROSS)gcc $(FLAGS) -nostdlib -Tprobe.ld -Wl,--gc-sections,--build-id=none entry.S lcdprobe.c -o build/lcdprobe.elf
	$(CROSS)objcopy -O binary build/lcdprobe.elf $@
	$(CROSS)objdump -d build/lcdprobe.elf > build/lcdprobe.disasm
	$(CROSS)size build/lcdprobe.elf
	! grep -E "l\.(mul|div)|jal.*__" build/lcdprobe.disasm
