//! Files that only their owner can read.

use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

/// Writes a file as a whole or not at all. A folder that is made for it belongs
/// to its owner alone too.
pub fn write(file: &Path, text: &str) -> io::Result<()> {
    // A link stays a link.
    let file = file.canonicalize().unwrap_or_else(|_| file.into());
    let folder = file.parent().ok_or_else(|| io::Error::other("this is not a file"))?;
    make_folder(folder)?;
    let mut name = file.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.new", std::process::id()));
    let new = folder.join(name);
    // Left by a program that was killed. Whatever is there is never written into.
    let _ = std::fs::remove_file(&new);
    let result = (|| {
        let mut opened = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
        opened.write_all(text.as_bytes())?;
        opened.sync_all()?;
        std::fs::rename(&new, &file)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}

pub fn make_folder(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn nobody_else_can_read_it() {
        let folder = std::env::temp_dir().join(format!("firstbeep-private-{}", std::process::id()));
        let file = folder.join("own/secret");
        write(&file, "a").unwrap();
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o600, 0o700));
        // Also if it was open to others before.
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o644)).unwrap();
        write(&file, "b").unwrap();
        assert_eq!((mode(&file), std::fs::read_to_string(&file).unwrap().as_str()), (0o600, "b"));
        assert_eq!(std::fs::read_dir(folder.join("own")).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
