//! The theme the person chose for the window, in a small file next to the history.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::store::private_folder;

/// No name of a theme is longer than this.
const MAX_BYTES: u64 = 16;

pub(crate) fn place(database: &Path) -> PathBuf {
    database.with_file_name("theme")
}

/// The name that was saved, which may not be the name of a theme. `None` if nothing was chosen.
pub fn saved_theme(database: &Path) -> Option<String> {
    let place = place(database);
    // Anything else, such as a pipe, could make the window wait forever.
    if !fs::symlink_metadata(&place).ok()?.is_file() {
        return None;
    }
    let mut name = String::new();
    let file = fs::File::open(place).ok()?;
    file.take(MAX_BYTES).read_to_string(&mut name).ok()?;
    Some(name.trim().to_owned())
}

/// `None` goes back to no choice.
pub fn save_theme(database: &Path, name: Option<&str>) -> io::Result<()> {
    let place = place(database);
    // Always a new file, so what was there decides neither the permission nor the place.
    match fs::remove_file(&place) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let Some(name) = name else {
        return Ok(());
    };
    private_folder(&place)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true).mode(0o600);
    options.open(place)?.write_all(name.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn keeps_the_choice_until_everything_is_deleted() {
        let folder = std::env::temp_dir().join(format!("verify-theme-{}", std::process::id()));
        let database = folder.join("verify.sqlite");
        assert_eq!(saved_theme(&database), None);
        save_theme(&database, None).unwrap();
        assert!(!folder.exists());

        save_theme(&database, Some("light")).unwrap();
        save_theme(&database, Some("dark")).unwrap();
        assert_eq!(saved_theme(&database).as_deref(), Some("dark"));
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&folder), mode(&place(&database))), (0o700, 0o600));

        // A link is neither read nor followed.
        let other = folder.join("other");
        fs::write(&other, "light").unwrap();
        fs::remove_file(place(&database)).unwrap();
        std::os::unix::fs::symlink(&other, place(&database)).unwrap();
        assert_eq!(saved_theme(&database), None);
        save_theme(&database, Some("dark")).unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "light");
        assert_eq!(saved_theme(&database).as_deref(), Some("dark"));
        fs::remove_file(other).unwrap();

        save_theme(&database, None).unwrap();
        assert_eq!(saved_theme(&database), None);
        fs::write(place(&database), "z".repeat(99)).unwrap();
        assert_eq!(saved_theme(&database).unwrap().len(), 16);
        assert!(Store::delete(&database).unwrap());
        assert!(!folder.exists());
    }
}
