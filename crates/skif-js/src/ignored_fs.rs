//! A [`FileSystem`] whose listings leave out the files that `.gitignore` and `.ignore` files hide.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use ignore::gitignore::Gitignore;
use skif_core::{DirEntry, FileSystem, HashMap, PathKind};

use crate::discover::{ignore_file_matcher, is_ignored};

/// The matchers of the ignore files from the root down to a directory, outermost first.
type Matchers = Arc<[Arc<Gitignore>]>;

/// `inner` with the files that the ignore files from `root` down hide left out of its listings, as the source walk of
/// [`discover`](crate::discover) leaves them out. Directories, reads and kinds are `inner`'s: a path that is asked for
/// by name still resolves, so only a search by glob never finds an ignored file. A directory outside `root` is listed
/// whole.
///
/// The tool configuration of a package is searched in a listing, and a compiled `vitest.config.js` that the build
/// writes beside `vitest.config.mts` is not part of the project on a clean checkout, so it must not take part in
/// what the search finds.
pub(crate) struct IgnoredFilesHidden<'a> {
    inner: &'a dyn FileSystem,
    root: &'a Path,
    matchers: Mutex<HashMap<PathBuf, Matchers>>,
}

impl<'a> IgnoredFilesHidden<'a> {
    pub(crate) fn new(inner: &'a dyn FileSystem, root: &'a Path) -> Self {
        Self {
            inner,
            root,
            matchers: Mutex::new(HashMap::default()),
        }
    }

    /// Whether an ignore file hides `dir`, a directory below the root, or one of its ancestors below the root.
    fn directory_hidden(&self, dir: &Path) -> bool {
        let Some(parent) = dir.parent().filter(|parent| parent.starts_with(self.root)) else {
            return false;
        };
        if !dir.starts_with(self.root) || dir == self.root {
            return false;
        }
        if self.directory_hidden(parent) {
            return true;
        }
        let Ok(parent_entries) = self.inner.read_dir_shared(parent) else {
            return false;
        };
        is_ignored(&self.matchers_in(parent, &parent_entries), dir, true)
    }

    /// The matchers that apply in `dir` (below the root), whose listing is `entries`.
    fn matchers_in(&self, dir: &Path, entries: &[DirEntry]) -> Matchers {
        let cached = self
            .matchers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
            .cloned();
        if let Some(matchers) = cached {
            return matchers;
        }
        let mut stack: Vec<Arc<Gitignore>> = match dir.parent().filter(|parent| parent.starts_with(self.root)) {
            Some(parent) => match self.inner.read_dir_shared(parent) {
                Ok(parent_entries) => self.matchers_in(parent, &parent_entries).to_vec(),
                Err(_) => Vec::new(),
            },
            None => Vec::new(),
        };
        if let Some(own) = ignore_file_matcher(self.inner, dir, entries, true) {
            stack.push(Arc::new(own));
        }
        let matchers: Matchers = stack.into();
        self.matchers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(dir.to_path_buf(), Arc::clone(&matchers));
        matchers
    }
}

impl FileSystem for IgnoredFilesHidden<'_> {
    fn read_to_string(&self, path: &Path) -> io::Result<Arc<str>> {
        self.inner.read_to_string(path)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<DirEntry>> {
        self.read_dir_shared(path).map(|entries| entries.to_vec())
    }

    fn read_dir_shared(&self, path: &Path) -> io::Result<Arc<[DirEntry]>> {
        let entries = self.inner.read_dir_shared(path)?;
        if !path.starts_with(self.root) || !entries.iter().any(|entry| entry.is_file) {
            return Ok(entries);
        }
        if self.directory_hidden(path) {
            return Ok(entries.iter().filter(|entry| entry.is_dir).cloned().collect());
        }
        let matchers = self.matchers_in(path, &entries);
        if matchers.is_empty() {
            return Ok(entries);
        }
        Ok(entries
            .iter()
            .filter(|entry| entry.is_dir || !is_ignored(&matchers, &entry.path, false))
            .cloned()
            .collect())
    }

    fn is_file(&self, path: &Path) -> bool {
        self.inner.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.inner.is_dir(path)
    }

    fn kind(&self, path: &Path) -> PathKind {
        self.inner.kind(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.canonicalize(path)
    }

    fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.inner.read_bytes(path)
    }

    fn read_prefix(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        self.inner.read_prefix(path, limit)
    }

    fn modified(&self, path: &Path) -> Option<SystemTime> {
        self.inner.modified(path)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use skif_core::MemoryFs;

    use super::*;

    fn listed(fs: &dyn FileSystem, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = fs
            .read_dir(Path::new(dir))
            .unwrap()
            .iter()
            .filter(|entry| entry.is_file)
            .map(|entry| entry.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn files_below_an_ignored_directory_are_hidden_at_any_depth() {
        let memory = MemoryFs::new()
            .with_file("/ws/.gitignore", "generated/\n")
            .with_file("/ws/generated/vitest.config.js", "")
            .with_file("/ws/generated/sub/vitest.config.js", "")
            .with_file("/ws/kept/sub/vitest.config.js", "");
        let fs = IgnoredFilesHidden::new(&memory, Path::new("/ws"));
        assert_eq!(listed(&fs, "/ws/generated"), Vec::<String>::new());
        assert_eq!(listed(&fs, "/ws/generated/sub"), Vec::<String>::new());
        assert_eq!(listed(&fs, "/ws/kept/sub"), ["vitest.config.js"]);
    }
}
