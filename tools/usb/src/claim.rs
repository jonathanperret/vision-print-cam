//! Who is using the camera: one claim, shared by every session and worktree on this computer, so that no one launches over another's
//! test. The file is run/camera-claim.json in the main folder, not in Git.
use crate::{Outcome, time};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, Write};
use std::path::Path;

const USAGE: &str = "\
claim                                       who has the camera
claim take \"SESSION\" \"WHAT FOR\" [MINUTES]   take or renew it (30 minutes if not said); exit 1 if another has it
claim done \"SESSION\"                        give it back

SESSION is the name other sessions can write to. `launch` takes the claim by itself (--who, --what) and refuses to launch over
another's. A claim ends by itself after its minutes.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub who: String,
    pub what: String,
    /// Unix time in seconds.
    pub until: f64,
}
impl std::fmt::Display for Claim {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}, for: {}, until {}", self.who, self.what, time::local(self.until, c"%H:%M"))
    }
}

/// `what(claim) -> (new claim, result)`, with the file locked.
fn change<T>(run: &Path, what: impl FnOnce(Option<Claim>) -> (Option<Claim>, T)) -> Result<T, String> {
    let path = run.join("camera-claim.json");
    let work = || -> std::io::Result<T> {
        std::fs::create_dir_all(run)?;
        let mut file = std::fs::OpenOptions::new().read(true).append(true).create(true).open(&path)?;
        file.lock()?;
        let mut text = Vec::new();
        file.read_to_end(&mut text)?;
        let old = serde_json::from_slice::<Claim>(&text).ok().filter(|c| c.until >= time::now());
        let (new, result) = what(old);
        file.rewind()?;
        file.set_len(0)?;
        if let Some(new) = new {
            file.write_all(serde_json::to_string(&new)?.as_bytes())?;
        }
        Ok(result)
    };
    work().map_err(|why| format!("{}: {why}", path.display()))
}

pub fn holder(run: &Path) -> Result<Option<Claim>, String> {
    change(run, |old| (old.clone(), old))
}
/// None if it is `who`'s now, otherwise the other's claim.
pub fn take(run: &Path, who: &str, what: &str, minutes: f64) -> Result<Option<Claim>, String> {
    change(run, |old| match old {
        Some(old) if old.who != who => (Some(old.clone()), Some(old)),
        old => {
            let until = (time::now() + 60.0 * minutes).max(old.map_or(0.0, |c| c.until));
            (Some(Claim { who: who.into(), what: what.into(), until }), None)
        }
    })
}
/// None if it is free now, otherwise the other's claim, which stays.
pub fn done(run: &Path, who: &str) -> Result<Option<Claim>, String> {
    change(run, |old| {
        let other = old.filter(|c| c.who != who);
        (other.clone(), other)
    })
}

pub fn main(run: &Path, args: &[String]) -> Outcome {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let minutes = |text: &str| text.parse::<f64>().ok().filter(|m| m.is_finite()).ok_or(format!("{text:?} is not a number of minutes"));
    match args[..] {
        [] => println!("{}", holder(run)?.map_or("free".into(), |c| format!("taken by {c}"))),
        ["take", who, what, ref rest @ ..] if rest.len() < 2 => {
            if let Some(other) = take(run, who, what, rest.first().map_or(Ok(30.0), |m| minutes(m))?)? {
                return Err(format!("taken by {other}"));
            }
            println!("{}", holder(run)?.map_or("free".into(), |c| format!("yours: {c}")));
        }
        ["done", who] => match done(run, who)? {
            Some(other) => return Err(format!("not yours: taken by {other}")),
            None => println!("free"),
        },
        _ => return Err(USAGE.into()),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time() {
        let run = std::env::temp_dir().join(format!("vpc-usb-claim-{}", std::process::id()));
        assert_eq!(holder(&run).unwrap(), None);
        assert_eq!(take(&run, "a", "x", 30.0).unwrap(), None);
        let first = holder(&run).unwrap().unwrap();
        assert_eq!(take(&run, "b", "y", 30.0).unwrap(), Some(first.clone()));
        assert_eq!(done(&run, "b").unwrap(), Some(first.clone()));
        assert_eq!(take(&run, "a", "z", 1.0).unwrap(), None); // renewed, never shortened
        assert_eq!(holder(&run).unwrap().unwrap(), Claim { what: "z".into(), ..first });
        assert_eq!(done(&run, "a").unwrap(), None);
        assert_eq!(holder(&run).unwrap(), None);
        assert_eq!(take(&run, "a", "x", -1.0).unwrap(), None); // over already
        assert_eq!(take(&run, "b", "y", 30.0).unwrap(), None);
        // as tools/camclaim.py writes it
        std::fs::write(run.join("camera-claim.json"), r#"{"who": "caf\u00e9", "what": "w", "until": 99999999999}"#).unwrap();
        assert_eq!(take(&run, "b", "y", 30.0).unwrap().unwrap().who, "café");
        std::fs::remove_dir_all(run).unwrap();
    }
}
