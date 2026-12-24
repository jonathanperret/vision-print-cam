/* Memory map of the launcher, which lists the programs on the card and starts the one chosen.
 *
 * Nothing is below 0x02151e00: a video clip that starts the launcher can only fill the RAM from 0x02151e00 to the end
 * (re/video/mkcodelaunch.py). So no LOW_RAM; CODEC_RAM is not needed.
 *
 * Keep it small. The launcher is still running while it reads the chosen program from the card, so the parts of that program that belong
 * where the launcher sits wait in the first 512 KB of RAM, which no program may reserve, until all of it is read. There is room for 504 KB
 * of them (apx_app_launch, appotech-sdk/src/app_launch.c). */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0, LENGTH = 0
         LOW_RAM (rw) : ORIGIN = 0, LENGTH = 0 }
INCLUDE ../apx/apx.ld
/* The screen buffers are left out on purpose: in EXTRA_RAM, only what lies below __extra_ram_end is kept intact while the chosen program is
 * read. With the buffers kept too, DOOM.APX would need more than the 504 KB. Nothing is drawn meanwhile, and after a failure the
 * picture is drawn anew. */
__extra_ram_end = __extra_bss_end;
