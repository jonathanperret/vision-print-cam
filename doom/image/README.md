# The DOOM image

`DOOM.APX`, for `/APPS` on a memory card, `tools/ramlaunch.py`, the emulator and its web page. Built from the submodule
`Action_Digital_Kids_Camera_DOOM` at commit `2b0ef42` (GPL v2, see its LICENSE) with `appotech-sdk` at `bb723dc`,
`make BOARD=vision-211646` in its `firmware/` folder; build `e8b086ed5eabebd1`. The page's workflow has no cross-compiler, so the image is
kept here. After a rebuild, copy `firmware/build/vision-211646/DOOM.APX` here and update this line.

It holds the game's data: id Software's shareware DOOM, converted and cut down to E1M1, and the music scores and instrument table taken from
it: not covered by the GPL or by our licence, see `doom/music/shareware/README.md`.
