#![forbid(unsafe_code)]

mod files;
#[cfg(target_os = "macos")]
mod keychain;

use std::path::PathBuf;
use std::time::Duration;

/// How long a Keychain call may take: past it the call is [`Error::Locked`].
pub const WAIT: Duration = Duration::from_secs(5);

const MAX: usize = 8192;

#[derive(PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Result<Self, Error> {
        if value.is_empty() || value.len() > MAX {
            return Err(Error::Size);
        }
        Ok(Self(value))
    }

    /// The value, for the one place that uses it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// Where a program's secrets are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// macOS: the Keychain service of every item.
    pub service: String,
    /// macOS: what each item's account name starts with, before the secret's name.
    pub prefix: String,
    /// Elsewhere: the folder of 0600 files, one per secret.
    pub files: PathBuf,
}

/// A saved secret's name and when it was saved (unix seconds), never its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The secret's name.
    pub name: String,
    /// When it was saved, when the store says.
    pub at: Option<u64>,
}

/// Why the store refused.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{} is wider than 0600: not read; fix: chmod 600 {}", .0.display(), .0.display())]
    Open(PathBuf),
    #[error("the Keychain did not answer in {} s: unlock it", WAIT.as_secs())]
    Locked,
    #[error(
        "this program has no Apple-issued signature, so its next build could not read a secret: nothing saved; install a signed build"
    )]
    Unsigned,
    #[error("the Keychain refused: {0}")]
    Refused(String),
    #[error(
        "{0:?} is not a secret's name: A-Z, a-z, 0-9, '.', '_' and '-', 1 to 128, not starting with '.'"
    )]
    Name(String),
    #[error("a secret is 1 to 8,192 bytes")]
    Size,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// A program's secrets at one [`Place`].
pub struct Store {
    place: Place,
}

impl Store {
    /// The store at `place`; nothing is opened until a call.
    #[must_use]
    pub fn open(place: Place) -> Self {
        Self { place }
    }

    pub fn get(&self, name: &str) -> Result<Option<Secret>, Error> {
        let file = self.file(name)?;
        #[cfg(target_os = "macos")]
        if let Some(v) = keychain::get(&self.place, name)? {
            return Ok(Some(v));
        }
        files::get(&file)
    }

    pub fn set(&self, name: &str, value: &Secret) -> Result<(), Error> {
        let file = self.file(name)?;
        if cfg!(target_os = "macos") {
            #[cfg(target_os = "macos")]
            return keychain::set(&self.place, name, value);
        }
        files::set(&file, value)
    }

    pub fn remove(&self, name: &str) -> Result<(), Error> {
        let file = self.file(name)?;
        #[cfg(target_os = "macos")]
        keychain::remove(&self.place, name)?;
        files::remove(&file)
    }

    pub fn saved(&self) -> Result<Vec<Saved>, Error> {
        #[cfg(target_os = "macos")]
        {
            let mut all = keychain::saved(&self.place)?;
            for file in files::saved(&self.place.files)? {
                if !all.iter().any(|k| k.name == file.name) {
                    all.push(file);
                }
            }
            all.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(all)
        }
        #[cfg(not(target_os = "macos"))]
        files::saved(&self.place.files)
    }

    pub fn adopt_files(&self) -> Result<Vec<String>, Error> {
        if !cfg!(target_os = "macos") {
            return Ok(Vec::new());
        }
        let names: Vec<String> = files::saved(&self.place.files)?
            .into_iter()
            .map(|s| s.name)
            .collect();
        for name in &names {
            let file = self.file(name)?;
            let Some(value) = files::get(&file)? else {
                continue;
            };
            self.set(name, &value)?;
            if self.get(name)?.as_ref() != Some(&value) {
                return Err(Error::Refused(format!(
                    "{name}: the Keychain did not keep it"
                )));
            }
            files::shred(&file)?;
        }
        Ok(names)
    }

    /// What stops this store: each file wider than 0600, a Keychain that does not answer, an unsigned program.
    #[must_use]
    pub fn problems(&self) -> Vec<Error> {
        let found = files::wide(&self.place.files);
        #[cfg(target_os = "macos")]
        let found: Vec<Error> = found
            .into_iter()
            .chain(keychain::problems(&self.place))
            .collect();
        found
    }

    fn file(&self, name: &str) -> Result<PathBuf, Error> {
        if !named(name) {
            return Err(Error::Name(name.to_owned()));
        }
        Ok(self.place.files.join(name))
    }
}

fn named(name: &str) -> bool {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b".-_".contains(&b);
    let fits = (1..=128).contains(&name.len()) && !name.starts_with('.');
    fits && name.bytes().all(ok)
}

#[cfg(kani)]
mod laws {
    use super::named;

    #[kani::proof]
    #[kani::unwind(6)]
    fn a_secret_name_stays_in_its_folder() {
        let bytes: [u8; 4] = kani::any();
        let len = kani::any_where(|n: &usize| *n <= bytes.len());
        let Ok(name) = core::str::from_utf8(&bytes[..len]) else {
            return;
        };
        let safe =
            |b: &u8| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_');
        let held = len > 0 && bytes[0] != b'.' && bytes[..len].iter().all(safe);
        assert!(named(name) == held);
        if held {
            assert!(!bytes[..len].contains(&b'/') && !bytes[..len].contains(&0) && name != "..");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::hash::{BuildHasher as _, RandomState};
    use std::path::Path;

    use super::*;

    pub(crate) struct Temp(pub(crate) PathBuf);

    impl Drop for Temp {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    pub(crate) fn temp(name: &str) -> Temp {
        let salt = RandomState::new().hash_one(name);
        let dir = std::env::temp_dir().join(format!("shed-secrets-{name}-{salt:x}"));
        std::fs::create_dir_all(dir.join("secrets")).unwrap();
        Temp(dir)
    }

    pub(crate) fn store(dir: &Path) -> Store {
        Store::open(Place {
            service: "shed-secrets-test".into(),
            prefix: format!("{}-", dir.display()),
            files: dir.join("secrets"),
        })
    }

    #[test]
    fn remove_removes_and_twice_is_once() {
        let d = temp("remove");
        let s = store(&d.0);
        std::fs::write(d.0.join("secrets/TOKEN"), "s3cret\n").unwrap();
        std::fs::write(d.0.join("secrets/KEEP"), "k\n").unwrap();
        for f in ["TOKEN", "KEEP"] {
            set_mode(&d.0.join("secrets").join(f), 0o600);
        }
        assert!(s.get("TOKEN").unwrap() == Some(secret("s3cret")));
        s.remove("TOKEN").unwrap();
        assert!(s.get("TOKEN").unwrap().is_none());
        assert!(!d.0.join("secrets/TOKEN").exists());
        s.remove("TOKEN").unwrap();
        assert!(s.get("KEEP").unwrap() == Some(secret("k")));
    }

    #[test]
    fn a_name_that_could_leave_the_folder_is_refused() {
        let d = temp("names");
        let s = store(&d.0);
        let v = Secret::new("v".into()).unwrap();
        for bad in ["", "..", ".hidden", "a/b", "a b", &"x".repeat(129)] {
            assert!(matches!(s.set(bad, &v), Err(Error::Name(_))), "{bad:?}");
            assert!(matches!(s.get(bad), Err(Error::Name(_))), "{bad:?}");
            assert!(matches!(s.remove(bad), Err(Error::Name(_))), "{bad:?}");
        }
        assert!(matches!(Secret::new(String::new()), Err(Error::Size)));
        assert!(matches!(Secret::new("x".repeat(8193)), Err(Error::Size)));
        assert!(Secret::new("x".repeat(8192)).is_ok());
        for good in ["a", "A.b_c-9", "-", &"x".repeat(128)] {
            assert_eq!(s.file(good).unwrap(), d.0.join("secrets").join(good));
        }
    }

    trait Hidden<By> {
        fn hidden() {}
    }
    struct Shown;
    struct Printed;
    impl<T> Hidden<()> for T {}
    impl<T: std::fmt::Debug> Hidden<Shown> for T {}
    impl<T: std::fmt::Display> Hidden<Printed> for T {}

    #[test]
    fn a_secret_builds_only_while_it_has_no_debug_or_display() {
        <Secret as Hidden<_>>::hidden();
    }

    #[test]
    fn saved_lists_a_secret_kept_in_its_file_beside_the_store_ones() {
        let d = temp("saved");
        let s = store(&d.0);
        std::fs::write(d.0.join("secrets/FILED"), "v\n").unwrap();
        set_mode(&d.0.join("secrets/FILED"), 0o600);
        let names: Vec<_> = s.saved().unwrap().into_iter().map(|x| x.name).collect();
        assert_eq!(names, ["FILED"]);
    }

    pub(crate) fn secret(v: &str) -> Secret {
        Secret::new(v.into()).unwrap()
    }

    pub(crate) fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}
