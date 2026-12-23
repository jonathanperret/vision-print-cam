#!/bin/bash
# Builds build/VPCCameraEndpoint.kext for Apple silicon, signed ad hoc (no Apple certificate). Needs Xcode (not only the command line
# tools' SDK without Kernel.framework). Installs and loads nothing.
set -euo pipefail
cd "$(dirname "$0")"
SDK=$(xcrun --sdk macosx --show-sdk-path)
K=$SDK/System/Library/Frameworks/Kernel.framework/Headers
OUT=build/VPCCameraEndpoint.kext/Contents
rm -rf build && mkdir -p "$OUT/MacOS"
FLAGS=(-arch arm64e -mmacosx-version-min=12.0 -isysroot "$SDK" -nostdinc -isystem "$K" -isystem "$SDK/usr/include" -mkernel -fno-builtin -fno-common -fno-stack-protector
       -DKERNEL -DKERNEL_PRIVATE -DDRIVER_PRIVATE -DAPPLE -DNeXT -Os -Wall)
xcrun clang -std=gnu11 "${FLAGS[@]}" -c kmod_info.c -o build/kmod_info.o
xcrun clang++ -std=gnu++17 "${FLAGS[@]}" -fapple-kext -fno-exceptions -fno-rtti -Wno-inconsistent-missing-override -c CameraEndpoint.cpp -o build/CameraEndpoint.o
xcrun clang++ -arch arm64e -mmacosx-version-min=12.0 -isysroot "$SDK" -nostdlib -Xlinker -kext -Xlinker -export_dynamic \
    build/kmod_info.o build/CameraEndpoint.o -lkmodc++ -lkmod -lcc_kext -o "$OUT/MacOS/VPCCameraEndpoint"
cp Info.plist "$OUT/Info.plist"
plutil -lint "$OUT/Info.plist"
codesign --force --sign - build/VPCCameraEndpoint.kext
codesign --verify --verbose=2 build/VPCCameraEndpoint.kext
file "$OUT/MacOS/VPCCameraEndpoint"
echo "built $(pwd)/build/VPCCameraEndpoint.kext"
