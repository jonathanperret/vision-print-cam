//! A long random use of a volume, with the library on one side and a model of the files on the other.
use super::*;
use fat::{Entry, Error, FileId, Mode};

const NAMES: [&str; 14] = [
    "A.TXT", "b.txt", "Mixed.Txt", "README", "noext", "a long name with spaces.jpeg", "a long name with others.jpeg", "a long name with spaces too.jpeg", "été à la plage.JPG",
    "Ελληνικά.txt", "日本語のファイル.bin", ".hidden", "two.dots.tar.gz", "emoji 😀.png",
];
const LONGEST: &str = "abcdefghijklmnopqrstuvwxyz0123456789 abcdefghijklmnopqrstuvwxyz0123456789 abcdefghijklmnopqrstuvwxyz0123456789 abcdefghijklmnopqrstuvwxyz0123456789 abcdefghijklmnopqrstuvwxyz0123456789 abcdefghijklmnopqrstuvwxyz0123456789 abcdefghijklmnopqrstuvwxyz0123456";

/// `None`: nobody knows (a file made longer by a seek, on FAT).
type Bytes = Vec<Option<u8>>;
struct Handle {
    id: FileId,
    path: String,
    at: usize,
    writes: bool,
}
struct Model {
    files: BTreeMap<String, Bytes>,
    dirs: Vec<String>,
    open: Vec<Handle>,
}
fn agree(real: &[u8], model: &[Option<u8>]) -> bool {
    real.len() == model.len() && real.iter().zip(model).all(|(r, m)| m.is_none_or(|m| m == *r))
}
/// The same name with other capitals, sometimes.
fn disguise(r: &mut Rng, path: &str) -> String {
    match r.below(3) {
        0 => path.to_uppercase().replace("ΆΣ", "Άς"),
        1 => path.to_lowercase(),
        _ => path.to_string(),
    }
}

/// On an empty volume.
pub fn play(ram: &Ram, kind: Kind, seed: u64, steps: usize) {
    let empty = check(&ram.0.borrow(), false).unwrap();
    assert!(empty.is_empty());
    let mut v = volume(ram);
    v.mount().unwrap();
    let mut r = Rng(seed * 7919 + 1);
    let mut m = Model { files: BTreeMap::new(), dirs: vec![String::new()], open: vec![] };
    let capacity = v.total_bytes() as usize;
    let largest = (capacity / 6).min(400_000);
    let mut buffer = vec![0u8; largest];
    let find = |m: &Model, path: &str| m.files.keys().chain(&m.dirs).find(|k| k.to_uppercase() == path.to_uppercase()).cloned();
    for step in 0..steps {
        let what = r.below(100);
        if std::env::var("FAT_LOG").is_ok() {
            println!("{step}: {what}; {:?} {:?}", m.files.keys(), m.dirs);
        }
        let new_path = |r: &mut Rng, m: &Model| {
            let dir = &m.dirs[r.below(m.dirs.len())];
            let name = match r.below(20) {
                0 => LONGEST.to_string(),
                1..=6 => format!("a long name number {}.data", r.below(30)),
                7..=9 => format!("PHO{:05}.JPG", r.below(40)),
                _ => NAMES[r.below(NAMES.len())].to_string(),
            };
            format!("{dir}/{name}")
        };
        match what {
            0..=19 if m.open.len() < 5 => {
                let path = new_path(&mut r, &m);
                let mode = [Mode::Read, Mode::Edit, Mode::CreateNew, Mode::Replace, Mode::Append][r.below(5)];
                let known = find(&m, &path);
                let writes = mode != Mode::Read;
                let got = v.open(&if known.is_some() { disguise(&mut r, &path) } else { path.clone() }, mode);
                let busy = known.as_ref().is_some_and(|k| m.open.iter().any(|h| h.path == *k && (writes || h.writes)));
                match got {
                    Ok(id) => {
                        assert!(!busy, "{path}");
                        let key = known.clone().unwrap_or(path);
                        assert!(known.is_none() == !m.files.contains_key(&key));
                        assert!(known.is_none() || mode != Mode::CreateNew);
                        assert!(known.is_some() || !matches!(mode, Mode::Read | Mode::Edit));
                        let bytes = m.files.entry(key.clone()).or_default();
                        if mode == Mode::Replace {
                            bytes.clear();
                        }
                        assert_eq!(v.len(id), bytes.len() as u64);
                        let at = if mode == Mode::Append { bytes.len() } else { 0 };
                        m.open.push(Handle { id, path: key, at, writes });
                    }
                    Err(Error::Locked) => assert!(busy),
                    Err(Error::Exists) => assert!(known.is_some() && mode == Mode::CreateNew),
                    Err(Error::NotFound) => assert!(known.is_none_or(|k| mode == Mode::Read && m.dirs.contains(&k)) && matches!(mode, Mode::Read | Mode::Edit), "{path} {mode:?}"),
                    Err(Error::Denied) => assert!(known.is_some_and(|k| m.dirs.contains(&k)) || kind != Kind::Fat32),
                    Err(Error::Full) => assert!(known.is_none()),
                    Err(e) => panic!("{path}: {e:?}"),
                }
                if m.open.last().is_some_and(|h| m.dirs.contains(&h.path)) {
                    panic!("a directory opened");
                }
            }
            20..=59 if !m.open.is_empty() => {
                let k = r.below(m.open.len());
                let (id, path, writes) = (m.open[k].id, m.open[k].path.clone(), m.open[k].writes);
                let h = &mut m.open[k];
                let bytes = m.files.get_mut(&path).unwrap();
                let n = match r.below(4) {
                    0 => r.below(64),
                    1 => 512 * r.below(20),
                    2 => r.below(5000),
                    _ => r.below(largest),
                };
                if writes && what < 42 {
                    let seed = r.next() as u8;
                    buffer[..n].iter_mut().enumerate().for_each(|(i, b)| *b = (i as u8).wrapping_mul(31) ^ (i >> 8) as u8 ^ seed);
                    let result = v.write(id, &buffer[..n]);
                    let done = v.position(id) as usize - h.at;
                    match result {
                        Ok(()) => assert_eq!(done, n),
                        Err(Error::Full) => assert!(done < n),
                        Err(e) => panic!("{e:?}"),
                    }
                    if bytes.len() < h.at + done {
                        bytes.resize(h.at + done, None);
                    }
                    for (m, b) in bytes[h.at..].iter_mut().zip(&buffer[..done]) {
                        *m = Some(*b);
                    }
                    h.at += done;
                    if bytes.len() > largest * 2 {
                        let to = r.below(largest);
                        v.seek(id, to as u64).unwrap();
                        v.truncate(id).unwrap();
                        bytes.truncate(to);
                        h.at = to;
                    }
                } else {
                    let got = v.read(id, &mut buffer[..n]).unwrap();
                    assert_eq!(got, n.min(bytes.len() - h.at));
                    assert!(agree(&buffer[..got], &bytes[h.at..h.at + got]), "step {step}: {path} at {}", h.at);
                    h.at += got;
                }
                assert_eq!(v.position(id), h.at as u64);
                assert_eq!(v.len(id), bytes.len() as u64);
            }
            60..=69 if !m.open.is_empty() => {
                let k = r.below(m.open.len());
                let h = &mut m.open[k];
                let bytes = m.files.get_mut(&h.path).unwrap();
                let past = if r.below(4) == 0 { 20000 } else { 1 };
                let to = r.below(bytes.len() + past);
                v.seek(h.id, to as u64).unwrap();
                h.at = v.position(h.id) as usize;
                if to > bytes.len() && h.writes {
                    assert!(h.at <= to && h.at >= bytes.len());
                    bytes.resize(h.at, if kind == Kind::ExFat { Some(0) } else { None });
                } else {
                    assert_eq!(h.at, to.min(bytes.len()));
                }
                if h.writes && r.below(3) == 0 {
                    v.truncate(h.id).unwrap();
                    bytes.truncate(h.at);
                }
                if r.below(4) == 0 {
                    v.sync(h.id).unwrap();
                }
            }
            70..=79 if !m.open.is_empty() => {
                let h = m.open.swap_remove(r.below(m.open.len()));
                v.close(h.id).unwrap();
                assert_eq!(v.read(h.id, &mut [0]), Err(Error::Closed));
            }
            80..=83 if m.dirs.len() < 8 => {
                let path = format!("{}/{}", m.dirs[r.below(m.dirs.len())], ["DIR", "a longer directory", "Été", "sub"][r.below(4)]);
                match v.create_dir(&path) {
                    Ok(()) => {
                        assert!(find(&m, &path).is_none());
                        m.dirs.push(path);
                    }
                    Err(Error::Exists) => assert!(find(&m, &path).is_some()),
                    Err(Error::Full) => {}
                    Err(Error::Denied) if kind != Kind::Fat32 => {}
                    Err(e) => panic!("{e:?}"),
                }
            }
            84..=89 => {
                let known: Vec<String> = m.files.keys().chain(&m.dirs[1..]).cloned().collect();
                if known.is_empty() {
                    continue;
                }
                let path = known[r.below(known.len())].clone();
                let busy = m.open.iter().any(|h| h.path == path);
                let holds = known.iter().any(|k| k.starts_with(&format!("{path}/")));
                match v.remove(&disguise(&mut r, &path)) {
                    Ok(()) => {
                        assert!(!busy && !holds);
                        m.files.remove(&path);
                        m.dirs.retain(|d| *d != path);
                    }
                    Err(Error::Locked) => assert!(busy),
                    Err(Error::Denied) => assert!(holds),
                    Err(e) => panic!("{path}: {e:?}"),
                }
            }
            90..=94 => {
                let known: Vec<String> = m.files.keys().chain(&m.dirs[1..]).cloned().collect();
                if known.is_empty() {
                    continue;
                }
                let from = known[r.below(known.len())].clone();
                let to = if r.below(5) == 0 { from.rsplit_once('/').map(|(d, n)| format!("{d}/{}", n.to_uppercase())).unwrap() } else { new_path(&mut r, &m) };
                let there = find(&m, &to);
                match v.rename(&from, &to) {
                    Ok(()) => {
                        assert!(there.is_none_or(|t| t == from));
                        let moved = |p: &String| p.strip_prefix(&from).filter(|x| x.is_empty() || x.starts_with('/')).map(|x| format!("{to}{x}"));
                        m.files = std::mem::take(&mut m.files).into_iter().map(|(k, b)| (moved(&k).unwrap_or(k), b)).collect();
                        m.dirs.iter_mut().for_each(|d| *d = moved(d).unwrap_or(d.clone()));
                        m.open.iter_mut().for_each(|h| h.path = moved(&h.path).unwrap_or(h.path.clone()));
                    }
                    Err(Error::Locked) => assert!(m.open.iter().any(|h| h.path == from)),
                    Err(Error::Exists) => assert!(there.is_some()),
                    Err(Error::Denied) => assert!(to.to_uppercase().starts_with(&format!("{}/", from.to_uppercase())) || kind != Kind::Fat32),
                    Err(Error::Full) => {}
                    Err(e) => panic!("{from} to {to}: {e:?}"),
                }
            }
            95..=96 => {
                let dir = m.dirs[r.below(m.dirs.len())].clone();
                let mut l = v.list(&disguise(&mut r, &format!("{dir}/"))).unwrap();
                let mut e = Entry::EMPTY;
                let mut got = Vec::new();
                while v.next(&mut l, &mut e).unwrap() {
                    got.push(e.name().collect::<String>());
                    assert_eq!(e.modified(), clock());
                }
                got.sort();
                let mut want: Vec<String> = m.files.keys().chain(&m.dirs[1..]).filter_map(|k| k.rsplit_once('/')).filter(|(d, _)| *d == dir).map(|(_, n)| n.to_string()).collect();
                want.sort();
                assert_eq!(got, want);
            }
            _ => {
                if r.below(3) == 0 {
                    m.open.clear();
                    v.unmount().unwrap();
                    let free = compare(ram, &m, kind, step);
                    v.mount().unwrap();
                    assert_eq!(v.free_bytes().unwrap(), free as u64);
                } else {
                    v.flush().unwrap();
                    compare(ram, &m, kind, step);
                }
            }
        }
    }
    v.unmount().unwrap();
    compare(ram, &m, kind, steps);
}
/// The volume by the other reader; the free bytes.
fn compare(ram: &Ram, m: &Model, kind: Kind, step: usize) -> usize {
    let i = ram.0.borrow();
    let tree = check(&i, false).unwrap_or_else(|e| panic!("{kind:?}, step {step}: {e}"));
    let names: Vec<&String> = tree.keys().collect();
    let mut want: Vec<&String> = m.files.keys().chain(&m.dirs[1..]).collect();
    want.sort();
    assert_eq!(names, want, "step {step}");
    for (path, bytes) in &m.files {
        assert!(agree(tree[path].as_ref().unwrap(), bytes), "{kind:?}, step {step}: {path}");
    }
    free_bytes(&i)
}

/// The free bytes, counted on a volume mounted for that alone.
fn free_bytes(i: &Image) -> usize {
    let mut copy = i.copy();
    // without FAT32's own count
    for s in 0..copy.sectors.min(2100) {
        let mut b = copy.get(s);
        if b[..4] == *b"RRaA" {
            b[488..492].fill(0xff);
            copy.set(s, &b);
        }
    }
    let ram = Ram::of(copy);
    let mut v = volume(&ram);
    v.mount().unwrap();
    v.free_bytes().unwrap() as usize
}
