//! The face that a picture closes into (src/hold.rs), as a table: the program has neither the memory to keep it drawn nor the time to draw it
//! for each picture of the animation. The same code draws it as in the starter and the camera application.
use splash::{AWAKE, HEIGHT, Order, WIDTH, draw};
use std::{collections::HashMap, env, fs, path::Path};

fn main() {
    let mut px = vec![0; WIDTH * HEIGHT].try_into().unwrap();
    draw(&mut px, Order::Panel, &AWAKE);
    let (mut runs, mut starts, mut known) = (Vec::new(), Vec::new(), HashMap::new());
    for two in px.chunks_exact(2 * HEIGHT) {
        let (first, second) = two.split_at(HEIGHT);
        let blocks: Vec<[u8; 4]> = (0..HEIGHT).step_by(2).map(|x| [first[x], first[x + 1], second[x], second[x + 1]]).collect();
        let mut line: Vec<u8> = Vec::new();
        for run in blocks.chunk_by(|a, b| a == b) {
            let one = run[0].iter().all(|p| *p == run[0][0]);
            line.push(run.len() as u8 | if one { 0x80 } else { 0 });
            line.extend(if one { &run[0][..1] } else { &run[0][..] });
        }
        let start = *known.entry(line).or_insert_with_key(|line| {
            runs.extend_from_slice(line);
            runs.len() - line.len()
        });
        starts.push(u16::try_from(start).unwrap());
    }
    let table = format!("static STARTS: [u16; {}] = {starts:?};\nstatic RUNS: [u8; {}] = {runs:?};\n", starts.len(), runs.len());
    fs::write(Path::new(&env::var_os("OUT_DIR").unwrap()).join("face.rs"), table).unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
