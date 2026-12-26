# Programs already built

They run as they are: nothing has to be compiled.

- In the emulator, once it is built (`cd emu && cargo build --release -p vpcemu`), from the repository's folder:
  `emu/target/release/vpcemu images/demo.elf --shot 4:demo.png`.
- On the camera, from its RAM: `cargo vpc launch images/demo.elf` (with `cargo vpc broker` running), or from the card's `APPS` folder with the
  [launcher](../rust-sdk/launcher/README.md).
- In a browser: [the web page](https://code.jonathanperret.net/vision-print-cam/) runs these files.

| File | Source | What |
|---|---|---|
| `hello.elf` | [example](../rust-sdk/example) | The example to start a program from |
| `demo.elf` | [demo](../rust-sdk/demo) | Demo |
| `camera.elf` | [camera-app](../rust-sdk/camera-app) | The camera's own application |
| `launcher.elf` | [launcher](../rust-sdk/launcher) | Starts programs from the memory card |
| `drive.elf` | [drive](../rust-sdk/drive) | Sunday Drive, a driving game |
| `windup.elf` | [windup](../rust-sdk/windup) | Windup Post, a game of parcels |
| `pagaille.elf` | [pagaille](../rust-sdk/pagaille) | La Grande Pagaille, races |
| `pd1000.elf` | [pd1000](../rust-sdk/pd1000) | Pocket Dimensional 1000 |
| `devices.elf`, `media.elf` | [devices](../rust-sdk/devices) | Sensors, printer, card and flash together; JPEG, microphone and video |
| `bracket.elf` | [bracket](../rust-sdk/bracket) | HDR photos |
| `compositor.elf`, `keys.elf`, `romprobe.elf` | [compositor](../rust-sdk/compositor), [keymeasure](../rust-sdk/keymeasure), [romprobe](../rust-sdk/romprobe) | Measurements of the hardware |

DOOM is with its data in [doom/image/](../doom/image/README.md).

A build does not change these files. To put a new one here: `cargo vpc build demo && cp rust-sdk/demo/build/demo.elf images/`. The programs that write the
flash are not kept here.
