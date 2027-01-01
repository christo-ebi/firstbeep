//! The folder that recordings go to.
//!
//! The recorder starts with a usual folder. If a person chooses another one, a
//! small file in the usual folder says where, so that this outlives a restart.

use std::io;
use std::path::{Path, PathBuf};

const NOTE: &str = "recordings-go-to.txt";

/// The folder that a person chose, or the usual one.
pub fn chosen(usual: &Path) -> PathBuf {
    let text = std::fs::read_to_string(usual.join(NOTE)).unwrap_or_default();
    let folder = Path::new(text.trim_end_matches('\n'));
    if folder.is_absolute() { folder.into() } else { usual.into() }
}

/// Remembers the choice.
pub fn choose(usual: &Path, folder: &Path) -> io::Result<()> {
    let note = usual.join(NOTE);
    if folder != usual {
        std::fs::create_dir_all(usual)?;
        // Replaced as a whole, so that half a path is never read.
        let new = note.with_extension("new");
        std::fs::write(&new, format!("{}\n", folder.display()))?;
        return std::fs::rename(new, note);
    }
    match std::fs::remove_file(note) {
        Err(problem) if problem.kind() != io::ErrorKind::NotFound => Err(problem),
        _ => Ok(()),
    }
}

/// All recordings in a folder, in no order.
pub fn recordings(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let files = std::fs::read_dir(folder).into_iter().flatten().filter_map(|file| Some(file.ok()?.path()));
    files.filter(|path| path.extension().is_some_and(|end| end == "db") && !name_of(path).starts_with('.'))
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Marks recordings that were brought here from elsewhere. A recorder must never
/// go on writing into one.
pub const IMPORTED: &str = "-imported";

/// The name without its end, for people and for names of other files.
pub fn stem_of(name: &str) -> &str {
    name.strip_suffix(".db").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_and_can_be_taken_back() {
        let usual = std::env::temp_dir().join(format!("firstbeep-folder-{}", std::process::id()));
        let other = usual.join("with space");
        assert_eq!(chosen(&usual), usual);
        choose(&usual, &other).unwrap();
        assert_eq!(chosen(&usual), other);
        std::fs::write(usual.join(NOTE), "not/absolute").unwrap();
        assert_eq!(chosen(&usual), usual);
        choose(&usual, &usual).unwrap();
        choose(&usual, &usual).unwrap();
        assert_eq!(chosen(&usual), usual);
        std::fs::remove_dir_all(&usual).unwrap();
    }
}
