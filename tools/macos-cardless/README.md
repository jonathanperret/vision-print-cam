# Entering the loader with no memory card, from a Mac with Apple silicon

**Never tried on a Mac or on the camera.** What was checked is at the end.

With no card, the camera is a webcam to the computer (USB `1908:3282`). Its firmware still accepts the drive commands on endpoint 1, `0xDA` (enter the
BootROM loader) included, but does not declare that endpoint, and macOS lets no program use an undeclared endpoint
(`../../re/usb-entry.md`). `VPCCameraEndpoint.kext` is a kernel extension of about 20 lines that corrects the endpoint list macOS holds for this one
camera, when it is plugged in, with a public kernel function (`IOUSBHostDevice::cacheDescriptor`). After that `enter.py` needs no privileges.

## The price

macOS only loads such an extension with a lower startup security, for the macOS installation that uses it and for as long as it is wanted:

- startup security from Full to **Reduced**, with third-party kernel extensions allowed;
- the **kernel-extension signature check** of System Integrity Protection off (the rest of SIP stays on), because the extension has no
  Apple certificate. Until this is undone, other unsigned extensions could be loaded too, though each still needs your approval and a restart.

A bug in a kernel extension can crash the Mac: save your work before plugging the camera in for the first time.

**Better: a second macOS just for this.** Apple's guide says that the policies are "for each installed operating system"
([Startup disk security policy control](https://support.apple.com/guide/security/sec7d92dc49f)). So: Disk Utility, add an APFS volume; install macOS on it; in recovery, pick
*that* system in Startup Security Utility and when `csrutil` asks. The everyday system keeps Full Security. Not tried; that `csrutil` is kept per system
too is from memory: check with `csrutil status` in the everyday system. Keep the second system on the internal disk (a forum post reports `kmutil load`
failing on external ones).

Recovery mode itself cannot replace this: it is where the policy is changed, and no way to load the extension inside it was found.

## Steps

1. **Recovery, once.** Shut down; hold the power button until "Loading startup options"; Options. Then
   - Utilities > Startup Security Utility > your disk > Reduced Security, and tick "Allow user management of kernel extensions from identified developers";
   - Utilities > Terminal: `csrutil enable --without kext`;
   - restart. `csrutil status` should then list `Kext Signing: disabled`.
2. **Build and install** (Xcode needed):
   ```sh
   tools/macos-cardless/build.sh
   sudo cp -R tools/macos-cardless/build/VPCCameraEndpoint.kext /Library/Extensions/
   sudo chown -R root:wheel /Library/Extensions/VPCCameraEndpoint.kext
   sudo kmutil load -p /Library/Extensions/VPCCameraEndpoint.kext
   ```
   macOS asks for approval in System Settings > Privacy & Security, then for a restart.
3. **Look** (changes nothing): camera with no card, on, plugged in; then `.venv/bin/python tools/macos-cardless/enter.py`. Expected: `endpoint 1 is declared` and an
   INQUIRY answer from the camera.
4. **Enter the loader and start a program**, with the broker running (`tools/camusb.py`). RAM only, as always:
   ```sh
   .venv/bin/python tools/macos-cardless/enter.py --loader && .venv/bin/python tools/ramlaunch.py DIR/build/NAME.manifest.json
   ```

## Undo

`sudo rm -R /Library/Extensions/VPCCameraEndpoint.kext`, restart into recovery, Terminal: `csrutil enable`, Startup Security Utility: Full Security, restart.

## If it does not work

- `kmutil load` says "Bad code signature" (exit 29): `Kext Signing` is still enabled, step 1.
- Interface 4 is not listed: `kmutil showloaded | grep VPC` (is it loaded?), then
  `log show --last 5m --predicate 'sender == "VPCCameraEndpoint" OR eventMessage CONTAINS "VPCCameraEndpoint"'` just after plugging in. "endpoint 1 declared (0x0)" means that it acted; if
  macOS still shows four interfaces, it read its copy earlier than expected.
- Interface 4 is there but the INQUIRY times out: the camera's USB hardware does not accept the packet in webcam mode. That is the question of test U1.

## The other route: a settings file alone, no code

Not usable as far as could be seen. Apple's header defines a device property `kUSBConfigurationDescriptorOverride`, which a code-less extension
could set, but the USB driver of macOS 12.6 does not contain that name at all, so nothing there reads it, and neither do the
kernels of macOS 15 and 26 on GitHub's runners (their virtual-machine variant), while the device-descriptor and string overrides are present. A settings-file extension can therefore not add the endpoint.

## Sources

- [Mac SSD Enclosure Disconnect Fix](https://github.com/sopenlaz0/mac-ssd-enclosure-disconnect-fix): a self-signed USB extension loaded on an M4 MacBook Air with macOS
  27.0.1; the recovery steps above, and the "Bad code signature" remark, are from its README.
- Apple, [Securely extending the kernel in macOS](https://support.apple.com/guide/security/sec8e454101b) and
  [Installing a custom kernel extension](https://developer.apple.com/documentation/apple-silicon/installing-a-custom-kernel-extension).
- Apple developer forums, [thread 768430](https://developer.apple.com/forums/thread/768430): how a matching extension acts on a USB device in `probe()` and steps aside.
- [Turning Apple retail technician's cables into JTAG probes](https://nyansatan.github.io/snr-udt-fw-patching/): the same idea with Apple's merge driver, to change a product id.

## Checked, and not

- Compiled for arm64e and signed ad hoc on GitHub's Apple silicon runners, against the SDKs of macOS 15 and 26; `kmutil libraries` finds all 298 symbols it leaves undefined in both kernels
  (`.github/workflows/macos-cardless.yml`).
- `gen_descriptor.py` takes the original descriptor from this camera's flash image; both parse, the new one with interface 4 added. The extension leaves any other device alone.
- In the emulator, the command block that `enter.py` sends reaches the loader hand-over in webcam mode (`emu-rs/fuzz`).
- **Not checked**: loading it; that macOS uses the replaced list in time (expected from how IOKit probes drivers, and from the header's description); macOS 27; anything on the camera.
