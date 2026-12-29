# GNU binutils for the camera's CPU as a distribution has them, for a computer without a package of them (macOS): tools/examples.py builds this
# image once and runs or1k-elf-as and the others in it. Ubuntu 24.04: binutils 2.42, which the reference names (docs/hardware/soc/programs.md).
FROM ubuntu:24.04
RUN apt-get update -q && apt-get install -y -q --no-install-recommends binutils-or1k-elf && rm -rf /var/lib/apt/lists/*
