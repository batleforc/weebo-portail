//! Which files of a repository's tree are read for its technologies (RFC
//! 0014 §4.2, §6.1): the tree comes from the forge, so every entry is
//! hostile (threat T3). A file is kept only when its last segment is one
//! of the six exact names, it is a regular file (mode `100644` or
//! `100755`: a symbolic link is `120000`), it lies three folders deep at
//! most, none of its folders is excluded, and its path is a [`RepoPath`].
//! The sixteen closest to the root are read, then by name.

use crate::interfaces::RepoPath;

use super::TechFile;

/// Folders below the root a file may lie in.
pub const MAX_DEPTH: usize = 3;
/// Files read per commit.
pub const MAX_TECH_FILES: usize = 16;

/// Folders never read, and any folder starting with a dot: vendored,
/// built, test or documentation trees name versions that are not the
/// project's.
const EXCLUDED: [&str; 12] = [
    "node_modules",
    "vendor",
    "target",
    "dist",
    "build",
    "examples",
    "example",
    "test",
    "tests",
    "testdata",
    "fixtures",
    "docs",
];

/// One entry of a forge's tree, as it says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    pub path: String,
    /// `blob`, `tree`, `commit` (a submodule).
    pub kind: String,
    /// `100644`, `100755`, `120000`, `040000`...
    pub mode: String,
}

/// What to read: at most [`MAX_TECH_FILES`], the root first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub files: Vec<(RepoPath, TechFile)>,
    /// How many entries qualified, read or not.
    pub candidates: usize,
}

/// The six names at the root: what is read when the tree cannot be listed.
pub fn root() -> Selection {
    let files: Vec<(RepoPath, TechFile)> = TechFile::ALL
        .into_iter()
        .filter_map(|f| RepoPath::parse(f.path()).ok().map(|p| (p, f)))
        .collect();
    Selection {
        candidates: files.len(),
        files,
    }
}

fn qualifies(e: &TreeEntry) -> Option<(usize, RepoPath, TechFile)> {
    if e.kind != "blob" || !matches!(e.mode.as_str(), "100644" | "100755") {
        return None;
    }
    let path = RepoPath::parse(&e.path).ok()?;
    let (dirs, name) = match path.as_str().rsplit_once('/') {
        Some((dirs, name)) => (dirs.split('/').collect::<Vec<_>>(), name),
        None => (Vec::new(), path.as_str()),
    };
    let file = TechFile::of_name(name)?;
    if dirs.len() > MAX_DEPTH
        || dirs
            .iter()
            .any(|d| d.starts_with('.') || EXCLUDED.contains(d))
    {
        return None;
    }
    Some((dirs.len(), path, file))
}

pub fn filter(entries: &[TreeEntry]) -> Selection {
    let mut kept: Vec<(usize, RepoPath, TechFile)> = entries.iter().filter_map(qualifies).collect();
    kept.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    kept.dedup_by(|a, b| a.1 == b.1);
    let candidates = kept.len();
    Selection {
        files: kept
            .into_iter()
            .take(MAX_TECH_FILES)
            .map(|(_, p, f)| (p, f))
            .collect(),
        candidates,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(path: &str) -> TreeEntry {
        TreeEntry {
            path: path.into(),
            kind: "blob".into(),
            mode: "100644".into(),
        }
    }

    fn paths(s: &Selection) -> Vec<&str> {
        s.files.iter().map(|(p, _)| p.as_str()).collect()
    }

    #[test]
    fn exact_names_three_folders_deep_the_root_first() {
        let s = filter(&[
            blob("ui/package.json"),
            blob("a/b/c/Containerfile"),
            blob("a/b/c/d/Containerfile"),
            blob("mise.lock"),
            blob("crates/x/Dockerfile.dev"),
            blob("crates/x/my-Containerfile"),
            blob(".mise.toml"),
            blob("README.md"),
        ]);
        assert_eq!(
            paths(&s),
            [
                ".mise.toml",
                "mise.lock",
                "ui/package.json",
                "a/b/c/Containerfile"
            ]
        );
        assert_eq!(s.files[2].1, TechFile::PackageJson);
    }

    #[test]
    fn excluded_and_hidden_folders_are_never_read() {
        let s = filter(&[
            blob("ui/node_modules/x/package.json"),
            blob("crates/domain/tests/fixtures/mise.lock"),
            blob("vendor/package.json"),
            blob(".github/Dockerfile"),
            blob("docs/package.json"),
            blob("examples/a/Containerfile"),
            blob("ui/package.json"),
        ]);
        assert_eq!(paths(&s), ["ui/package.json"]);
    }

    /// T3: hostile paths are dropped, never read.
    #[test]
    fn hostile_tree_paths_are_dropped() {
        let long = format!("{}/package.json", "a".repeat(10_000));
        let s = filter(&[
            blob("../package.json"),
            blob("a/../package.json"),
            blob("%2e%2e/package.json"),
            blob("/package.json"),
            blob("https://x/package.json"),
            blob("a b/package.json"),
            blob("a\n/package.json"),
            blob("a//package.json"),
            blob(&long),
        ]);
        assert_eq!(s, Selection::default());
    }

    #[test]
    fn symlink_entries_are_dropped() {
        let link = TreeEntry {
            mode: "120000".into(),
            ..blob("package.json")
        };
        let dir = TreeEntry {
            kind: "tree".into(),
            mode: "040000".into(),
            ..blob("mise.lock")
        };
        let module = TreeEntry {
            kind: "commit".into(),
            mode: "160000".into(),
            ..blob("Dockerfile")
        };
        let exec = TreeEntry {
            mode: "100755".into(),
            ..blob("Containerfile")
        };
        assert_eq!(
            paths(&filter(&[link, dir, module, exec])),
            ["Containerfile"]
        );
    }

    #[test]
    fn sixteen_closest_are_read_and_the_rest_counted() {
        let entries: Vec<TreeEntry> = (0..19)
            .map(|i| blob(&format!("p{i:02}/package.json")))
            .chain([blob("Containerfile"), blob("Containerfile")])
            .collect();
        let s = filter(&entries);
        assert_eq!((s.files.len(), s.candidates), (16, 20));
        assert_eq!(s.files[0].0.as_str(), "Containerfile");
        assert_eq!(s.files[15].0.as_str(), "p14/package.json");
        assert_eq!(root().files.len(), 6);
    }
}
