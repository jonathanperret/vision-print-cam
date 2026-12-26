//! `cargo run --example sheet OUT.ppm`: the face at each step, for a look on the computer.
use splash::*;

fn main() {
    let looks: Vec<Look> = [0, 24, 64, 110, 150, 190, 230, 256].map(waking).into_iter().chain([40, 100, 160, 256].map(jump)).collect();
    let (across, down) = (4, looks.len().div_ceil(4));
    let mut out = vec![0; across * WIDTH * down * HEIGHT * 3];
    let mut px: Box<Pixels> = vec![0; WIDTH * HEIGHT].try_into().unwrap();
    for (n, look) in looks.iter().enumerate() {
        draw(&mut px, Order::Rows, look);
        for (i, &p) in px.iter().enumerate() {
            let at = (n / across * HEIGHT + i / WIDTH) * across * WIDTH + n % across * WIDTH + i % WIDTH;
            out[3 * at..][..3].copy_from_slice(&colour(p));
        }
    }
    let head = format!("P6 {} {} 255\n", across * WIDTH, down * HEIGHT);
    std::fs::write(std::env::args().nth(1).expect("OUT.ppm"), [head.into_bytes(), out].concat()).unwrap();
}
