// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Update;
use crate::identifier::{file_identifier, identifier, is_identifier};
use crate::list::{File, List};
use crate::metadata::{Declaration, Metadata};
use crate::pattern;
use crate::process::{self, failed};
use bake::{Error, Result};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The record's file name, in the corpus's directory.
const RECORD: &str = "readme.md";

/// Git's options for every command on the checkout, so that it holds the files as they are committed: without line-ending conversion, whatever the user's configuration, and with symbolic links as links, which are refused.
const GIT_OPTIONS: [&str; 8] = [
    "-c",
    "core.autocrlf=false",
    "-c",
    "core.eol=lf",
    "-c",
    "core.symlinks=true",
    "-c",
    "advice.detachedHead=false",
];

/// The checkout's attributes, which take precedence over the repository's own `.gitattributes`, so that no file is converted, filtered or re-encoded when it is checked out.
const ATTRIBUTES: &str = "* -text -eol -filter -ident -working-tree-encoding\n";

/// A corpus a suite vendors, as it declares it in `[package.metadata.conformance.corpus.NAME]`:
///
/// ```toml
/// [package.metadata.conformance.corpus.hpack-test-case]
/// repository = "https://github.com/http2jp/hpack-test-case"
/// license = "MIT"
/// license-file = "LICENSE"
/// include = ["*/story_*.json"]
/// list = "src/hpack_test_case.rs"
/// case = "story"
/// ```
///
/// The name is lowercase ASCII letters, digits and hyphens, starting with a letter. The files are vendored in `fixtures/NAME` in the suite's package, with their licence file and a record. `include` gives the files to take as patterns of paths in the repository, where `*` matches any part of one component and `**` any number of components. `list` is the generated case list, relative to the suite's manifest: a module of the suite's library. `case` is the path, in the suite's crate, of its function from a `base_conformance::CorpusFile` to the file's case. An optional `note` adds to the record what the declaration does not say.
#[derive(Clone, Debug)]
pub struct Corpus {
    name: String,
    package: String,
    package_directory: PathBuf,
    /// Where the corpus is fetched: `target/conformance/corpus/NAME` in the workspace root, whatever Cargo's target directory, so that workspaces sharing one, such as worktrees, do not share a checkout.
    checkout: PathBuf,
    declaration: Declaration,
    /// The list's module path in the suite's library, such as `hpack_test_case`.
    module: String,
}

/// A file of the checkout: its `/`-separated path, with `U+FFFD` for what is not UTF-8, and why it cannot be vendored, if it cannot.
struct Entry {
    path: String,
    refusal: Option<&'static str>,
}

/// Whether `name` can name a corpus: lowercase ASCII letters, digits and hyphens, starting with a letter.
fn is_name(name: &str) -> bool {
    name.starts_with(|character: char| character.is_ascii_lowercase())
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

/// Whether `path` is a relative path of plain components, none empty, `.` or `..`.
fn is_plain(path: &str) -> bool {
    path.split('/')
        .all(|component| !matches!(component, "" | "." | ".."))
}

/// The module path of the list at `list`, relative to the suite's manifest, if it is a module of the suite's library: under `src/`, a file of identifiers, and not the library's or a binary's root.
fn module(list: &str) -> Option<String> {
    let module = list.strip_prefix("src/")?.strip_suffix(".rs")?;
    let components: Vec<&str> = module
        .strip_suffix("/mod")
        .unwrap_or(module)
        .split('/')
        .collect();
    (components.iter().all(|component| is_identifier(component))
        && !matches!(components.as_slice(), ["lib" | "main"] | ["bin", ..]))
    .then(|| components.join("::"))
}

/// Every file in `directory`, after `prefix`, apart from Git's own directory; `named` is whether `prefix` is UTF-8.
fn walk(directory: &Path, prefix: &str, named: bool, entries: &mut Vec<Entry>) {
    for entry in fs::read_dir(directory).expect("the checkout is readable") {
        let entry = entry.expect("the checkout is readable");
        let name = entry.file_name();
        let path = format!("{prefix}{}", name.to_string_lossy());
        if path == ".git" {
            continue;
        }
        let named = named && name.to_str().is_some();
        let file_type = entry.file_type().expect("the checkout is readable");
        if file_type.is_dir() {
            walk(&entry.path(), &format!("{path}/"), named, entries);
        } else {
            let refusal = if !named {
                Some("is not named in UTF-8")
            } else if !file_type.is_file() {
                Some("is a symbolic link or special file, not a regular file")
            } else {
                None
            };
            entries.push(Entry { path, refusal });
        }
    }
}

/// Treats a missing file as done.
fn absent(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Removes `directory` and everything in it, if it exists.
fn remove(directory: &Path) -> io::Result<()> {
    absent(fs::remove_dir_all(directory))
}

fn git(checkout: &Path, arguments: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command
        .env("LC_ALL", "C")
        .env_remove("LANGUAGE")
        .arg("-C")
        .arg(checkout)
        .args(GIT_OPTIONS)
        .args(arguments);
    process::output(command, &format!("git {}", arguments.join(" ")))
        .map(|output| output.trim().to_owned())
}

/// Adds to a failed fetch of `revision` that an abbreviated commit cannot be fetched, when it looks like one.
fn fetch_failed(revision: &str) -> impl FnOnce(Error) -> Error {
    move |error| {
        if (4..40).contains(&revision.len())
            && revision.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            Error::new(format!(
                "{error}; if `{revision}` abbreviates a commit, give the commit in full, or a tag or branch: Git cannot fetch an abbreviated commit"
            ))
        } else {
            error
        }
    }
}

impl Corpus {
    /// The corpus `name`, as a package of the workspace at `manifest` declares it.
    ///
    /// # Errors
    ///
    /// When `name` cannot name a corpus; when no package or more than one declares it; when its declaration is malformed, names a list that is not a module of the suite's library, a case that is not a path, or a licence file or pattern that is not a relative path of plain components; when another corpus of the package would have the same section in the case list; or when `cargo metadata` fails.
    pub fn find(manifest: &Path, name: &str) -> Result<Self> {
        if !is_name(name) {
            return Err(Error::new(format!(
                "the corpus name `{name}` must be lowercase ASCII letters, digits and hyphens, starting with a letter"
            )));
        }
        let metadata = Metadata::read(manifest, false)?;
        let suites = metadata.suites()?;
        let declaring: Vec<_> = suites
            .iter()
            .filter_map(|(package, conformance)| {
                conformance
                    .corpus
                    .get(name)
                    .map(|declaration| (*package, conformance, declaration))
            })
            .collect();
        let [(package, conformance, declaration)] = declaring.as_slice() else {
            let mut names: Vec<&str> = suites
                .iter()
                .flat_map(|(_, conformance)| conformance.corpus.keys().map(String::as_str))
                .collect();
            names.sort_unstable();
            names.dedup();
            let mut packages: Vec<&str> = declaring
                .iter()
                .map(|(package, _, _)| package.name.as_str())
                .collect();
            packages.sort_unstable();
            return Err(Error::new(format!(
                "the corpus `{name}` must be declared by one package, in `[package.metadata.conformance.corpus.{name}]`; it is declared by {packages:?}, and the workspace declares {names:?}"
            )));
        };
        let refuse = |problem: String| Error::new(format!("the corpus `{name}`'s {problem}"));
        let module = module(&declaration.list).ok_or_else(|| {
            refuse(format!(
                "list, `{}`, must be a module of the suite's library, such as `src/{}.rs`",
                declaration.list,
                identifier(name)
            ))
        })?;
        if !declaration.case.split("::").all(is_identifier) {
            return Err(refuse(format!(
                "case, `{}`, must be the path of the suite's function from a `CorpusFile` to its case, such as `stories::story`",
                declaration.case
            )));
        }
        if let Some(path) = [&declaration.license_file]
            .into_iter()
            .chain(&declaration.include)
            .find(|path| !is_plain(path))
        {
            return Err(refuse(format!(
                "licence file and patterns must be relative paths in the repository, without empty, `.` or `..` components, unlike `{path}`"
            )));
        }
        let section = identifier(name);
        if let Some(other) = conformance
            .corpus
            .keys()
            .find(|other| *other != name && identifier(other) == section)
        {
            return Err(refuse(format!(
                "section in its case list, `{section}`, would be the corpus `{other}`'s too; rename one of them"
            )));
        }
        Ok(Self {
            name: name.to_owned(),
            package: package.name.clone(),
            package_directory: package
                .manifest_path
                .parent()
                .expect("a manifest is in a directory")
                .to_owned(),
            checkout: metadata
                .workspace_root
                .join("target")
                .join("conformance")
                .join("corpus")
                .join(name),
            declaration: (*declaration).clone(),
            module,
        })
    }

    /// Fetches the corpus at `revision` into its checkout, byte for byte as committed, returning the commit.
    fn fetch(&self, revision: &str) -> Result<String> {
        let checkout = self.checkout.as_path();
        let preparing = || failed(format!("preparing {}", checkout.display()));
        remove(checkout)
            .and_then(|()| fs::create_dir_all(checkout))
            .map_err(preparing())
            .and_then(|()| git(checkout, &["init", "--quiet"]))
            .and_then(|_| {
                let info = checkout.join(".git").join("info");
                fs::create_dir_all(&info)
                    .and_then(|()| fs::write(info.join("attributes"), ATTRIBUTES))
                    .map_err(preparing())
            })
            .and_then(|()| {
                git(
                    checkout,
                    &[
                        "fetch",
                        "--quiet",
                        "--depth",
                        "1",
                        "--",
                        &self.declaration.repository,
                        revision,
                    ],
                )
                .map_err(fetch_failed(revision))
            })
            .and_then(|_| git(checkout, &["checkout", "--quiet", "FETCH_HEAD", "--"]))
            .and_then(|_| git(checkout, &["rev-parse", "--verify", "HEAD"]))
    }

    /// Fetches the corpus at `revision`, a commit, tag or branch, into `target/` in the workspace root; replaces its vendored directory, `fixtures/NAME` in the suite's package, with the files its declaration takes, its licence file and a record; and writes its case list.
    ///
    /// Every file is checked before the directory is touched, and the new directory is written beside it and renamed into its place, so that a failure leaves the vendored corpus as it was.
    ///
    /// # Errors
    ///
    /// When the corpus cannot be fetched at `revision`; when the declaration takes no file, names a licence file the repository does not have, takes a file at the record's path, takes two files with the same case identifier, or takes a file, or names a licence file, that is a symbolic link or special file, or not named in UTF-8; when a file it takes is not UTF-8; or when the files cannot be written.
    pub fn update(&self, revision: &str) -> Result<Update> {
        let commit = self.fetch(revision)?;
        let checkout = self.checkout.as_path();
        let declaration = &self.declaration;
        let problem = |problem: String| {
            Err(Error::new(format!(
                "the corpus `{}` at {commit}: {problem}",
                self.name
            )))
        };
        let mut entries = Vec::new();
        walk(checkout, "", true, &mut entries);
        entries.sort_unstable_by(|entry, other| entry.path.cmp(&other.path));
        let taken: Vec<&Entry> = entries
            .iter()
            .filter(|entry| {
                declaration
                    .include
                    .iter()
                    .any(|pattern| pattern::matches(pattern, &entry.path))
            })
            .collect();
        if taken.is_empty() {
            return problem(format!("no file matches {:?}", declaration.include));
        }
        let Ok(license) =
            entries.binary_search_by(|entry| entry.path.as_str().cmp(&declaration.license_file))
        else {
            return problem(format!(
                "there is no licence file `{}`",
                declaration.license_file
            ));
        };
        let license = &entries[license];
        let license_taken = taken.iter().any(|entry| entry.path == license.path);
        let copied: Vec<&Entry> = taken
            .iter()
            .copied()
            .chain((!license_taken).then_some(license))
            .collect();
        if let Some((entry, refusal)) = copied
            .iter()
            .find_map(|entry| entry.refusal.map(|refusal| (entry, refusal)))
        {
            return problem(format!("`{}` {refusal}", entry.path));
        }
        if let Some(entry) = copied
            .iter()
            .find(|entry| entry.path.eq_ignore_ascii_case(RECORD))
        {
            return problem(format!(
                "`{}` would replace the record, `{RECORD}`",
                entry.path
            ));
        }
        let files: Vec<File> = taken
            .iter()
            .map(|entry| File {
                identifier: file_identifier(&entry.path),
                path: entry.path.clone(),
            })
            .collect();
        let mut identifiers = HashMap::with_capacity(files.len());
        for file in &files {
            if let Some(earlier) = identifiers.insert(file.identifier.as_str(), file.path.as_str())
            {
                return problem(format!(
                    "`{earlier}` and `{}` would both be the case `{}`",
                    file.path, file.identifier
                ));
            }
        }
        let contents: Vec<Vec<u8>> = copied
            .iter()
            .map(|entry| fs::read(checkout.join(&entry.path)).expect("the checkout is readable"))
            .collect();
        if let Some(file) = files
            .iter()
            .zip(&contents)
            .find_map(|(file, contents)| std::str::from_utf8(contents).is_err().then_some(file))
        {
            return problem(format!(
                "`{}` is not UTF-8, as `include_str!` requires",
                file.path
            ));
        }
        let fixtures = self.package_directory.join("fixtures");
        let directory = fixtures.join(&self.name);
        let staging = fixtures.join(format!(".{}.update", self.name));
        let previous = fixtures.join(format!(".{}.previous", self.name));
        let relative = format!("fixtures/{}", self.name);
        let list = self.package_directory.join(&declaration.list);
        let command = self.command(&commit);
        remove(&staging)
            .and_then(|()| {
                copied
                    .iter()
                    .zip(&contents)
                    .try_for_each(|(entry, contents)| {
                        let target = staging.join(&entry.path);
                        fs::create_dir_all(
                            target
                                .parent()
                                .expect("a vendored file is in the corpus's directory"),
                        )
                        .and_then(|()| fs::write(&target, contents))
                    })
            })
            .and_then(|()| {
                fs::write(
                    staging.join(RECORD),
                    self.record(&command, &commit, files.len()),
                )
            })
            .and_then(|()| remove(&previous))
            .and_then(|()| absent(fs::rename(&directory, &previous)))
            .and_then(|()| fs::rename(&staging, &directory))
            .inspect_err(|_| {
                // Best effort: the failure is what is reported.
                let _ = remove(&staging);
            })
            .and_then(|()| remove(&previous))
            .and_then(|()| {
                fs::create_dir_all(
                    list.parent()
                        .expect("the list is in the suite's `src` directory"),
                )
            })
            .and_then(|()| {
                let source = List {
                    name: &self.name,
                    command: &command,
                    directory: &relative,
                    depth: Path::new(&declaration.list).components().count() - 1,
                    module: &self.module,
                    case: &declaration.case,
                    license: &declaration.license_file,
                    files: &files,
                }
                .source();
                fs::write(&list, source)
            })
            .map_err(failed(format!("writing the corpus `{}`", self.name)))
            .map(|()| Update {
                corpus: self.name.clone(),
                package: self.package.clone(),
                repository: declaration.repository.clone(),
                revision: commit.clone(),
                file_count: files.len(),
                directory,
                list,
            })
    }

    fn command(&self, commit: &str) -> String {
        format!(
            "cargo bake conformance:corpus:update {} --revision {commit}",
            self.name
        )
    }

    /// The record: where the files came from, at which revision, under which licence, and what was taken.
    fn record(&self, command: &str, commit: &str, file_count: usize) -> String {
        let declaration = &self.declaration;
        let note = declaration
            .note
            .as_ref()
            .map(|note| format!("{}\n\n", note.trim()))
            .unwrap_or_default();
        let include: Vec<String> = declaration
            .include
            .iter()
            .map(|pattern| format!("`{pattern}`"))
            .collect();
        format!(
            "# {name}\n\nVendored from <{repository}> at `{commit}`, unchanged, by `{command}`, as `{package}` declares it in `[package.metadata.conformance.corpus.{name}]`. It is licensed under {license}; its licence file, `{license_file}`, is beside this record.\n\n{note}The {file_count} files matching {include} are taken, each a case in `{list}`.\n\nThe record is generated with the files: update the corpus rather than editing either.\n",
            name = self.name,
            repository = declaration.repository,
            package = self.package,
            license = declaration.license,
            license_file = declaration.license_file,
            include = include.join(", "),
            list = declaration.list,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{is_name, is_plain, module};

    #[test]
    fn validates_names_and_paths() {
        assert!(is_name("hpack-test-case"));
        assert!(is_name("qifs2"));
        assert!(!is_name(""));
        assert!(!is_name("2qifs"));
        assert!(!is_name("-qifs"));
        assert!(!is_name("Qifs"));
        assert!(!is_name("q_ifs"));
        assert!(!is_name("../qifs"));
        assert!(is_plain("LICENSE"));
        assert!(is_plain("**/*.json"));
        assert!(!is_plain(""));
        assert!(!is_plain("/LICENSE"));
        assert!(!is_plain("a//b"));
        assert!(!is_plain("./LICENSE"));
        assert!(!is_plain("../LICENSE"));
        assert!(!is_plain("a/"));
    }

    #[test]
    fn finds_the_list_module() {
        assert_eq!(module("src/stories.rs").as_deref(), Some("stories"));
        assert_eq!(module("src/corpus/mod.rs").as_deref(), Some("corpus"));
        assert_eq!(
            module("src/corpus/stories.rs").as_deref(),
            Some("corpus::stories")
        );
        for list in [
            "stories.rs",
            "src/stories",
            "src/lib.rs",
            "src/main.rs",
            "src/mod.rs",
            "src/bin/stories.rs",
            "src/../stories.rs",
            "src//stories.rs",
            "src/hpack-test-case.rs",
            "src/type.rs",
            "src/lib.rs/stories.rs",
        ] {
            assert_eq!(module(list), None, "{list}");
        }
    }
}
