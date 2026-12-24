//! The least a program can be: it starts, checks the base of the library, and says so in the log.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::{format, vec::Vec};
use jt5295::{clock, console, end, exception, heap, println, rt, time};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    println!("hello: {:?}, {} divided by 7 is {} rest {}, swapped {:#x}", clock::pll(), 1000003, core::hint::black_box(1000003) / 7,
        core::hint::black_box(1000003) % 7, core::hint::black_box(0x0102_0304_0506_0708u64).swap_bytes());
    // copies of all alignments
    let source: Vec<u8> = (0..200).map(|i| i as u8 ^ 0x5a).collect();
    for from in 0..5 {
        for to in 0..5 {
            for length in [0, 1, 3, 4, 17, 64, 150] {
                let mut out = [0xeeu8; 200];
                out[to..to + length].copy_from_slice(&source[from..from + length]);
                assert!(out.iter().enumerate().all(|(i, &b)| b == if (to..to + length).contains(&i) { source[i - to + from] } else { 0xee }));
                out.copy_within(from..from + length, to);
            }
        }
    }
    {
        let mut kept: Vec<Vec<u8>> = Vec::new();
        for i in 1..400usize {
            kept.push(alloc::vec![i as u8; i * 7 % 300]);
            if i % 3 == 0 {
                kept.swap_remove(i * 31 % kept.len());
            }
        }
        assert!(kept.iter().all(|v| v.iter().all(|&b| b == v[0])));
    }
    println!("heap {:?}", heap::stats());
    let start = time::ticks();
    time::delay_ms(700);
    println!("700 ms are {} ticks; stack left {}; {}", time::ticks() - start, rt::stack_left(), format!("{:.3}", 3.14159f32));
    println!("previous crash: {:?}", exception::previous().map(|c| c.vector));
    println!("hello: done");
    console::flush();
    end::to_loader();
    0
}
