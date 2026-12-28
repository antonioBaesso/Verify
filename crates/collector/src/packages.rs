//! Asks pacman who owns a file and what a package depends on. It only uses queries.

use std::collections::HashMap;

use crate::journal::{output, run};
use crate::{Error, Result};

/// Files per call, so the command line does not grow without limit.
const MAX_PATHS: usize = 200;

/// Folders that are links to others. Pacman answers with the real one.
const LINKS: [(&str, &str); 6] = [
    ("/bin/", "/usr/bin/"),
    ("/sbin/", "/usr/bin/"),
    ("/usr/sbin/", "/usr/bin/"),
    ("/lib/", "/usr/lib/"),
    ("/lib64/", "/usr/lib/"),
    ("/usr/lib64/", "/usr/lib/"),
];

/// The path in the form pacman knows, or `None` if no package could own it.
pub fn path(text: &str) -> Option<String> {
    let real =
        |(link, folder): &(&str, &str)| Some(format!("{folder}{}", text.strip_prefix(link)?));
    let text = LINKS
        .iter()
        .find_map(real)
        .unwrap_or_else(|| text.to_owned());
    let local = text.starts_with("/usr/local/");
    let known = ["/usr/", "/etc/", "/opt/"];
    (!local && known.iter().any(|start| text.starts_with(start))).then_some(text)
}

/// The package behind each file, and how many answers made no sense. Files without an owner are
/// left out.
pub fn owners(paths: &[String]) -> Result<(HashMap<String, String>, u64)> {
    let (mut found, mut unread) = (HashMap::new(), 0);
    for paths in paths.chunks(MAX_PATHS) {
        let mut args = vec!["-Qo", "--"];
        args.extend(paths.iter().map(String::as_str));
        // It ends with an error if any of the files has no owner, which is normal here.
        let result = run("pacman", &args)?;
        if !matches!(result.status.code(), Some(0 | 1)) {
            return Err(Error::Unreadable { name: "pacman" });
        }
        let (owners, skipped) = parse_owners(&String::from_utf8_lossy(&result.stdout));
        found.extend(owners);
        unread += skipped;
    }
    Ok((found, unread))
}

fn parse_owners(text: &str) -> (HashMap<String, String>, u64) {
    let owner = |line: &str| {
        let (path, owner) = line.rsplit_once(" is owned by ")?;
        let (package, _version) = owner.split_once(' ')?;
        is_name(package).then(|| (path.to_owned(), package.to_owned()))
    };
    let (mut found, mut unread) = (HashMap::new(), 0);
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match owner(line) {
            Some((path, package)) => {
                found.insert(path, package);
            }
            None => unread += 1,
        }
    }
    (found, unread)
}

/// These names reach the terminal.
fn is_name(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic())
}

/// What each installed package needs and offers.
#[derive(Default)]
pub struct Installed {
    depends: HashMap<String, Vec<String>>,
    /// Who offers each name, with and without the version.
    provides: HashMap<String, Vec<String>>,
    /// Lines and names that made no sense.
    pub unread: u64,
}

pub fn installed() -> Result<Installed> {
    let installed = parse_installed(&output("pacman", &["-Qi"])?);
    if installed.depends.is_empty() {
        return Err(Error::Unreadable { name: "pacman" });
    }
    Ok(installed)
}

fn parse_installed(text: &str) -> Installed {
    let mut found = Installed::default();
    let mut package = "";
    // Lines that start with a space continue a field that is not used here.
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with(' '))
    {
        let Some((key, value)) = line.split_once(':') else {
            found.unread += 1;
            continue;
        };
        let items = || value.split_whitespace().filter(|item| *item != "None");
        match key.trim_end() {
            "Name" => {
                package = Some(value.trim()).filter(|v| is_name(v)).unwrap_or("");
                found.unread += u64::from(package.is_empty());
            }
            _ if package.is_empty() => {}
            "Provides" => {
                for item in items() {
                    let mut names = vec![item, without_version(item)];
                    names.dedup();
                    for name in names {
                        let providers = found.provides.entry(name.to_owned()).or_default();
                        providers.push(package.to_owned());
                    }
                }
            }
            "Depends On" => {
                let (good, bad): (Vec<_>, Vec<_>) =
                    items().map(str::to_owned).partition(|item| is_name(item));
                found.unread += bad.len() as u64;
                found.depends.insert(package.to_owned(), good);
            }
            _ => {}
        }
    }
    found
}

fn without_version(text: &str) -> &str {
    text.split(['<', '>', '=']).next().unwrap_or(text)
}

impl Installed {
    /// The packages that satisfy the direct dependencies of another one. A dependency nobody
    /// satisfies keeps its own name: it may be the package that was removed.
    pub fn dependencies(&self, package: &str) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for item in self.depends.get(package).into_iter().flatten() {
            let name = without_version(item);
            if self.depends.contains_key(name) {
                found.push(name.to_owned());
                continue;
            }
            // The version comes first: `lib.so=1-64` and `lib.so=1-32` have different owners.
            let providers = self.provides.get(item).or_else(|| self.provides.get(name));
            match providers {
                Some(providers) => found.extend(providers.iter().cloned()),
                None => found.push(name.to_owned()),
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// How many installed packages directly need each one.
    pub fn dependents(&self) -> HashMap<String, usize> {
        let mut found = HashMap::new();
        for package in self.depends.keys().flat_map(|name| self.dependencies(name)) {
            *found.entry(package).or_default() += 1;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_asks_about_files_a_package_could_own() {
        assert_eq!(path("/usr/bin/a").as_deref(), Some("/usr/bin/a"));
        for link in ["/bin/a", "/sbin/a", "/usr/sbin/a"] {
            assert_eq!(path(link).as_deref(), Some("/usr/bin/a"));
        }
        assert_eq!(path("/usr/lib64/a").as_deref(), Some("/usr/lib/a"));
        for other in ["", "a", "/home/user/a", "/usr/local/bin/a", "/app/bin/a"] {
            assert_eq!(path(other), None);
        }
    }

    #[test]
    fn reads_the_owners() {
        let text = "/usr/bin/a is owned by a 1-1\n/usr/bin/b is owned by \u{1b}[2J 1-1\nnoise\n";
        let (owners, unread) = parse_owners(text);
        assert_eq!((owners.len(), unread), (1, 2));
        assert_eq!(owners["/usr/bin/a"], "a");
    }

    #[test]
    fn finds_who_satisfies_each_dependency() {
        let installed = parse_installed(
            "Name            : app\nProvides        : None\n\
             Depends On      : sh  lib.so=1-64  glibc>=2  gone\n\
             Optional Deps   : x: y\n\u{20}                 Depends On : wrong\n\n\
             Name            : bash\nProvides        : sh\nDepends On      : glibc\n\n\
             Name            : lib\nProvides        : lib.so=1-64\nDepends On      : None\n\n\
             Name            : lib32-lib\nProvides        : lib.so=1-32\nDepends On      : None\n\n\
             Name            : glibc\nProvides        : None\nDepends On      : None\n",
        );
        assert_eq!(
            installed.dependencies("app"),
            ["bash", "glibc", "gone", "lib"]
        );
        assert!(installed.dependencies("glibc").is_empty());
        assert_eq!(installed.dependents()["glibc"], 2);
        assert_eq!(installed.unread, 0);
        let broken = parse_installed(
            "noise\nName : \u{1b}[2J\nDepends On : x\nName : a\nDepends On : \u{7}\n",
        );
        assert_eq!(broken.unread, 3);
        assert!(installed.dependencies("unknown").is_empty());
    }
}
