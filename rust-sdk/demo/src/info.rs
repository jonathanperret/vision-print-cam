//! INFO: what the image knows about itself: build, uptime, frames, sound, heap, memory layout, and the frame time of each screen
//! visited (drawing, palette conversion, waiting for the screen) against the 33 ms of a frame at 30 per second.
//! PRINT held 2 s panics on purpose, to show the panic screen.
use crate::{SCREENS, Shell, ui};
use alloc::format;
use apx::Key;
use apx::display::Rgb;
use apx::time::Instant;
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_7X13_BOLD};

pub fn run(sh: &mut Shell) {
    sh.enter(5);
    let mut pal = ui::base_palette();
    pal.set(16, Rgb::new(20, 26, 40));
    sh.board.display.set_palette(&pal);
    let mut print_since: Option<Instant> = None;
    loop {
        let ev = sh.begin();
        if crate::pressed(&ev, Key::Back) {
            return;
        }
        if sh.held(Key::Print) {
            let since = *print_since.get_or_insert_with(Instant::now);
            if since.ms_since() > 2000 {
                // A bounds check the compiler cannot remove: the index comes from the key ladder.
                let table = [1u8, 2, 3, 4];
                let i = core::hint::black_box(sh.board.keys.ladder() as usize);
                let _ = core::hint::black_box(table[i]);
            }
        } else {
            print_since = None;
        }

        let up = sh.started.ms_since() / 1000;
        let ds = sh.board.display.stats();
        let (blocks, underruns) = apx::sound::stats();
        let heap = apx::heap::stats();
        let mem = apx::mem::layout();
        let mut uart: apx::sys::apx_uart_info = unsafe { core::mem::zeroed() };
        unsafe { apx::sys::apx_uart_get_info(&mut uart) };
        let keys = sh.board.keys.info();
        let fps = sh.fps_text();

        let f = &mut sh.board.frame;
        let _ = embedded_graphics::draw_target::DrawTarget::clear(f, ui::INK);
        ui::header(f, "INFO", &fps);
        let left = [
            ("BOARD", format!("vision-211646")),
            ("CPU", format!("JT5295 OR1K 144 MHz")),
            ("BUILD", format!("{}", apx::BUILD_ID)),
            ("RUSTC", format!("{}", env!("RUSTC_VERSION_TEXT"))),
            ("UPTIME", format!("{}:{:02}", up / 60, up % 60)),
            ("HEAP", format!("{} B, peak {}", heap.in_use, heap.peak)),
            ("ALLOCS", format!("{}  failed {}", heap.allocations, heap.failures)),
            ("RUNTIME", format!("{} KiB of 128", mem.runtime_used / 1024)),
            ("RUST CODE", format!("{} KiB", mem.rust_code / 1024)),
            ("BANK", format!("{} KiB of 768", mem.extra_used / 1024)),
        ];
        let right = [
            ("FRAMES", format!("{}", ds.frames)),
            ("DROPPED", format!("{}", ds.dropped)),
            ("DMA", format!("{}", ds.dma_transfers)),
            ("LCD T/O", format!("{}", ds.timeouts)),
            ("SOUND", format!("{} blk", blocks)),
            ("UNDERRUN", format!("{}", underruns)),
            ("UART TX", format!("{} B", uart.tx_bytes)),
            ("ADC T/O", format!("{}", keys.adc_timeouts)),
        ];
        for (i, (k, v)) in left.iter().enumerate() {
            let y = 26 + 10 * i as i32;
            ui::text(f, k, 8, y, &FONT_6X10, ui::DIM);
            ui::text(f, v, 68, y, &FONT_6X10, ui::TEXT);
        }
        for (i, (k, v)) in right.iter().enumerate() {
            let y = 26 + 10 * i as i32;
            ui::text(f, k, 210, y, &FONT_6X10, ui::DIM);
            ui::text(f, v, 264, y, &FONT_6X10, ui::TEXT);
        }

        // Frame time per screen.
        let (x0, y0, scale_w) = (60, 152, 240u32);
        ui::text(f, "FRAME TIME, MS", 8, y0 - 15, &FONT_7X13_BOLD, ui::TEXT);
        ui::text_right(f, "draw  convert  wait", 300, y0 - 14, &FONT_6X10, ui::DIM);
        let budget = 33_333u32;
        let px = |us: u32| (us.min(40_000) * scale_w / 40_000).max(if us > 0 { 1 } else { 0 });
        let mut row = 0;
        for (n, p) in sh.perf.iter().enumerate() {
            if p.frames == 0 {
                continue;
            }
            let y = y0 + 10 * row;
            row += 1;
            ui::text(f, SCREENS[n], 8, y, &FONT_6X10, ui::TEXT);
            let (a, b, c) = (px(p.render_us), px(p.convert_us), px(p.wait_us));
            ui::fill(f, x0, y + 1, a, 7, ui::ACCENT);
            ui::fill(f, x0 + a as i32, y + 1, b, 7, ui::BLUE);
            ui::fill(f, x0 + (a + b) as i32, y + 1, c, 7, ui::LINE);
        }
        let xb = x0 + (budget * scale_w / 40_000) as i32;
        ui::fill(f, xb, y0 - 2, 1, 10 * row.max(1) as u32 + 2, ui::YELLOW);
        ui::text(f, "33", xb + 3, y0 + 10 * row.max(1) - 9, &FONT_6X10, ui::YELLOW);
        ui::footer(f, "BACK menu   hold PRINT 2 s: test the panic screen");
        sh.end();
    }
}
