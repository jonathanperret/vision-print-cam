# The stock video player: lengths taken from the file

2026-12-23, cloud session. Read in this camera's stock firmware (`dumps/stock-flash.bin`, RAM addresses), then played in `emu` through the stock
Play Back page. **These test files were not tried on the camera**; the clips of `video-codelaunch.md`, which use finding 1, were. The test files come from `video/mkavi.py` and hold only the letter A as filler;
the script that played and checked them, `video/run_emu_checks.sh`, was removed on 2026-12-23 (in Git up to commit `119ce5a`).

## How a video is read

- `0x02044690` opens the file. `0x0205ec8c` walks the header; `0x0205eabc` is its read window. Then one of two sets of routines reads the index:
  table `0x0207c3ac` for `idx1`, `0x0207c3c0` for OpenDML (`indx`).
- `0x02043eb4` runs the player: asks for the next chunk's position and length (`0x0205f0b8`), then reads length + 8 bytes into a buffer.
- The file read (`0x02060228`, then `0x02063a34`) cuts a length only to what is left in the file. Nothing above it compares a length with a buffer.

Buffers, as allocated in the emulator, one after the other:

| Address | Size | Use |
|---|---|---|
| `0x02143e00` | `0x8000` | header window, then index (OpenDML: first half video, second half sound) |
| `0x0214be00` | 3 x `0x2000` | sound |
| `0x02151e00` | 2 x `0x80000` | frames |
| `0x02251e00` | | free memory, up to the stack at the end of RAM (`0x02400000`) |

## Findings

| # | What | Where | In the emulator (test file) |
|---|---|---|---|
| 1 | Frame length from the index, unchecked | `0x020440b0..0x020440c0` | `0x120a1a` bytes read into a `0x80000` buffer, past the end of both (`frame`). The first frame is read when the page opens, before playing (`frame0`) |
| 2 | Sound chunk length, the same | `0x02044498..0x020444a8` | `0x20008` bytes read into a `0x2000` buffer (`audio`) |
| 3 | OpenDML index chunk length (`dwSize` of the super-index entry) | video `0x0205f8fc` and, going backwards, `0x0205fa14`; sound `0x0205fbfc`, `0x0205fd2c` | `0x20110` bytes read into the `0x8000` buffer (`odml`, video going forwards; the other three were only read in the code). The loop after it (`0x0205f994`) takes 8 from every second word, by the same length |
| 4 | Huffman table length in a frame's JPEG header: the bug of `usb-entry.md`, last section | `0x0203c80c` | frames go through the same parser (`0x0203d03c`, `0x0203c9dc`, `0x0203c4dc`); filler after its last table (`dht`) |
| 5 | Colour component id of the JPEG scan header used as an index | `0x0203c8e8..0x0203c934` | writes two values of 0 to 15 at `0x02082b74 + 2 * id`, so up to `0x02082d73`, which is inside the player's variables. Id `fe` wrote `0x02082d70` and `71` (`sos`) |
| 6 | Chunk sizes are signed in the header walk | `0x0205eabc` | no overflow: a `JUNK` chunk of size -8 is skipped backwards and the parser loops (`neg`; not returned after 0.9 s, nor after 1.8 s in an earlier run) |

## What it could be used for

Finding 1 reaches the stack: with a first frame of 2.7 MiB (`stack`), opening the Play Back page ends in a bus error with **the stack pointer
loaded from the file** (r1 = `41414141`, at `0x02066288`). Return addresses are saved beside it, so starting a program from the card on the stock
firmware, without a flash write, looks possible. **Not shown**: no return address was controlled and no code was run.

It needs a card the camera accepts, with the file named `VIDEO/MOV00001.AVI` (`MOV` and five digits; `MOV0001.AVI` was not listed).

## Limits

- The emulator's card and JPEG decoder are invented, and so partly is what happens at a memory fault. The camera's buffers may lie elsewhere,
  and it may crash differently.
- The emulated screen never showed the video, and the sound stopped after three chunks (its end is not signalled).
- Not looked at: the MP3 and WAV players, recording, the decoder hardware's own behaviour with bad data.
