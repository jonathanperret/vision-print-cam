# The DOOM image of the web page

Built from the submodule `Action_Digital_Kids_Camera_DOOM` at commit `1f12547` (GPL v2, see its LICENSE) with `appotech-sdk` at `cf1af21`,
`make BOARD=vision-211646` in its `firmware/` folder; build `1eb5067ecd88c92c`. The page's workflow has no cross-compiler, so the image is
kept here. After a rebuild, copy `doom.manifest.json` and the `doom.segment*.bin` files it names from `firmware/build/vision-211646/` here
and update this line. The image contains the E1M1 and intro music scores and the instrument table taken from the shareware DOOM data;
the game's data file itself is not here, the page fetches it from the upstream port's repository.
