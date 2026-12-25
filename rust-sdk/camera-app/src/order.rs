//! Putting a list in order, small: the library's own sort is made again for each type, and took 8.6 KB of the flash, packed, for two lists.
use alloc::{string::String, vec::Vec};

/// Puts `items` in the order of their keys; those with the same key stay as they were.
pub fn by_key<T>(items: &mut Vec<T>, key: impl Fn(&T) -> (u32, String)) {
    let order = order(&items.iter().map(key).collect::<Vec<_>>());
    let mut old: Vec<Option<T>> = core::mem::take(items).into_iter().map(Some).collect();
    items.extend(order.into_iter().filter_map(|i| old[i as usize].take()));
}

/// Where the keys stand in order: a heap sort, which needs no more memory and no more time for a list already in order or upside down.
fn order(keys: &[(u32, String)]) -> Vec<u32> {
    let mut at: Vec<u32> = (0..keys.len() as u32).collect();
    let before = |a: u32, b: u32| (&keys[a as usize], a) < (&keys[b as usize], b);
    let mut top = at.len() / 2;
    let mut end = at.len();
    while end > 1 {
        if top > 0 {
            top -= 1;
        } else {
            end -= 1;
            at.swap(0, end);
        }
        let mut i = top;
        while 2 * i + 1 < end {
            let mut below = 2 * i + 1;
            if below + 1 < end && before(at[below], at[below + 1]) {
                below += 1;
            }
            if !before(at[i], at[below]) {
                break;
            }
            at.swap(i, below);
            i = below;
        }
    }
    at
}

/// On the computer: `rustc --edition 2024 --test src/order.rs` (run_emu_checks.sh).
#[cfg(test)]
extern crate alloc;
#[cfg(test)]
#[test]
fn as_the_library_does() {
    let mut seed = 7u32;
    for n in (0..70).chain([500, 3000]) {
        for kinds in [1, 5, 100_000] {
            let mut ours: Vec<(u32, String, u32)> = (0..n).map(|i| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 8) % kinds, alloc::format!("{}", (seed >> 20) % 7), i)
            }).collect();
            let mut library = ours.clone();
            by_key(&mut ours, |i| (i.0, i.1.clone()));
            library.sort_by_cached_key(|i| (i.0, i.1.clone()));
            assert_eq!(ours, library);
        }
    }
}
