# The DOOM image, for the web page and the memory card

Built from the submodule `Action_Digital_Kids_Camera_DOOM` at commit `098e615` (GPL v2, see its LICENSE) with `appotech-sdk` at `cf1af21`,
`make BOARD=vision-211646` in its `firmware/` folder; build `dfec6f5e71924253`. The page's workflow has no cross-compiler, so the image is
kept here. After a rebuild, copy `doom.manifest.json` and the `doom.segment*.bin` files it names from `firmware/build/vision-211646/` here,
remake `DOOM.APX` (below) and update this line. The image contains the E1M1 and intro music scores and the instrument table taken from the shareware DOOM data;
the page fetches the game's data file from the upstream port's repository.

`DOOM.APX` is the same image with that data file packed inside, for `/APPS` on a memory card (see `sdboot/README.md`, also for the command
that makes it). The data is id Software's shareware DOOM, converted and cut down to E1M1: not covered by the GPL or by our licence, see
`doom/music/shareware/README.md`.
