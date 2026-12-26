//! The rotation engine (0x898c.., clock gate 0x8844 bit 2): turns an NV21 picture by a quarter to the left, a landscape picture into the panel's own order.
//! As the stock firmware does at 0x0202dc5c; docs/hardware/soc/copy.md.
use crate::{cache, global::Global, service, spr, spr::fixed, time};

/// Planes at `luma` and `chroma`, `pitch` bytes from a line to the next in both.
#[derive(Clone, Copy)]
pub struct Planes {
    pub luma: u32,
    pub chroma: u32,
    pub pitch: u32,
}
static OPEN: Global<bool> = Global::new(false);

/// Turns the `width` x `height` picture in `from` into `to`, `height` x `width`, serving the drivers meanwhile: 1.34 ms for 320 x 240. False if a size
/// or an address will not do (even sizes, pitches multiples of 32, `from` at multiples of 64, `to` of 32), or the engine did not end.
///
/// # Safety
/// The planes are the caller's, `to` nobody else's: the CPU has written nothing there that is still in its cache, or [`cache::flush`]ed it.
pub unsafe fn left(from: Planes, to: Planes, width: u32, height: u32) -> bool {
    let fits = |p: Planes, across: u32, down: u32, at: u32| {
        let in_ram = |a: u32, n: u32| a % at == 0 && (cache::RAM..cache::RAM_END).contains(&a) && n <= cache::RAM_END - a;
        across != 0 && across <= p.pitch && p.pitch <= 4096 && p.pitch % 32 == 0 && down <= 4096 && in_ram(p.luma, p.pitch * down) && in_ram(p.chroma, p.pitch * down / 2)
    };
    if (width | height) & 1 != 0 || !fits(from, width, height, 64) || !fits(to, height, width, 32) {
        return false;
    }
    if !OPEN.get() {
        OPEN.set(true);
        spr::clear(0x8844, 1 << 2);
        spr::clear(0x8880, 8); // its reset
        for _ in 0..200 {
            unsafe { core::arch::asm!("l.nop", options(nomem, nostack)) };
        }
        spr::set(0x8880, 8);
    }
    cache::clean(from.luma, (from.pitch * height) as usize);
    cache::clean(from.chroma, (from.pitch * height / 2) as usize);
    fixed::write::<0x898c>(1);
    fixed::write::<0x89a8>(1);
    fixed::write::<0x89a0>((height - 1) << 16 | (width - 1));
    fixed::write::<0x8990>(from.luma);
    fixed::write::<0x8994>(from.chroma);
    fixed::write::<0x8998>(to.luma);
    fixed::write::<0x899c>(to.chroma);
    fixed::write::<0x89a4>((to.pitch / 4) << 16 | from.pitch / 4);
    fixed::write::<0x898c>(1 | 1 << 31);
    let done = time::wait_while(3277, || {
        service::poll();
        fixed::read::<0x89a8>() & 1 == 0
    });
    fixed::write::<0x89a8>(1);
    cache::invalidate(to.luma, (to.pitch * width) as usize);
    cache::invalidate(to.chroma, (to.pitch * width / 2) as usize);
    done
}
