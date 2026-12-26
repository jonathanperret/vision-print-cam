//! Where the shared `run` folder is: in the main checkout, for every worktree of the project.
use std::path::{Path, PathBuf};

/// The main checkout's folder, for a path inside it or inside one of its worktrees. Submodules are walked out of.
fn main_folder(from: &Path) -> Option<PathBuf> {
    for folder in from.ancestors().filter(|f| f.join("dumps/bootrom.bin").is_file()) {
        let git = folder.join(".git");
        if git.is_dir() {
            return Some(folder.into());
        }
        if let Ok(text) = std::fs::read_to_string(&git) {
            let private = folder.join(text.strip_prefix("gitdir:")?.trim());
            let common = std::fs::read_to_string(private.join("commondir")).ok()?;
            return private.join(common.trim()).canonicalize().ok()?.parent().map(Path::to_path_buf);
        }
    }
    None
}

/// The program's own place comes first, not the current folder: the broker's socket must be the one everybody shares.
pub fn run_folder() -> Result<PathBuf, String> {
    let own = std::env::current_exe().and_then(|p| p.canonicalize()).ok();
    let places = [own, Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))), std::env::current_dir().ok()];
    let main = places.into_iter().flatten().find_map(|p| main_folder(&p)).ok_or("the project's folder was not found")?;
    Ok(main.join("run"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_leads_to_the_main_folder() {
        let base = std::env::temp_dir().join(format!("vpc-usb-repo-{}", std::process::id()));
        for folder in ["main/.git/worktrees/side", "main/dumps", "side/dumps", "side/tools/usb"] {
            std::fs::create_dir_all(base.join(folder)).unwrap();
        }
        let base = base.canonicalize().unwrap();
        std::fs::write(base.join("main/dumps/bootrom.bin"), "").unwrap();
        std::fs::write(base.join("side/dumps/bootrom.bin"), "").unwrap();
        std::fs::write(base.join("main/.git/worktrees/side/commondir"), "../..\n").unwrap();
        std::fs::write(base.join("side/.git"), format!("gitdir: {}\n", base.join("main/.git/worktrees/side").display())).unwrap();
        assert_eq!(main_folder(&base.join("side/tools/usb")), Some(base.join("main")));
        assert_eq!(main_folder(&base.join("main/dumps")), Some(base.join("main")));
        assert_eq!(main_folder(&base), None);
        std::fs::remove_dir_all(base).unwrap();
    }
}
