// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Update;
use crate::metadata::{Declaration, Metadata};
use crate::pattern;
use crate::process::{self, failed};
use bake::{Error, Result};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The record's file name, in the corpus's directory.
const RECORD: &str = "readme.md";

/// A corpus a suite vendors, as it declares it in `[package.metadata.conformance.corpus.NAME]`:
///
/// ```toml
/// [package.metadata.conformance.corpus.hpack-test-case]
/// repository = "https://github.com/http2jp/hpack-test-case"
/// license = "MIT"
/// license-file = "LICENSE"
/// include = ["*/story_*.json"]
/// directory = "fixtures/hpack-test-case"
/// list = "src/hpack_test_case.rs"
/// case = "story"
/// ```
///
/// `include` gives the files to take as patterns of paths in the repository, where `*` matches any part of one component and `**` any number of components. `directory` and `list` are relative to the suite's manifest: the vendored files, with their licence file and a record, and the generated case list, a module of the suite's library. `case` is the path, in the suite's crate, of its function from a `base_conformance::CorpusFile` to the file's case. An optional `note` adds to the record what the declaration does not say.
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

/// A vendored file: its path in the corpus, and its case's identifier.
struct File {
    path: String,
    identifier: String,
}

/// `text` as a Rust identifier: lower case, with `_` for anything else, and a leading `_` before a digit.
fn identifier(text: &str) -> String {
    let identifier: String = text
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if identifier.starts_with(|character: char| character.is_ascii_digit()) {
        format!("_{identifier}")
    } else {
        identifier
    }
}

/// The file's case identifier: its path without the extension, as an identifier.
fn file_identifier(path: &str) -> String {
    let (directory, name) = path
        .rsplit_once('/')
        .map_or(("", path), |(directory, name)| (directory, name));
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    identifier(format!("{directory}/{stem}").trim_start_matches('/'))
}

/// Every file in `directory`, as `/`-separated paths after `prefix`, apart from Git's own directory.
fn walk(directory: &Path, prefix: &str, paths: &mut Vec<String>) {
    for entry in fs::read_dir(directory).expect("the checkout is readable") {
        let entry = entry.expect("the checkout is readable");
        let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if path == ".git" {
            continue;
        }
        if entry
            .file_type()
            .expect("the checkout is readable")
            .is_dir()
        {
            walk(&entry.path(), &format!("{path}/"), paths);
        } else {
            paths.push(path);
        }
    }
}

/// Removes `directory` and everything in it, if it exists.
fn remove(directory: &Path) -> io::Result<()> {
    match fs::remove_dir_all(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn git(checkout: &Path, arguments: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(checkout).args(arguments);
    process::output(command, &format!("git {}", arguments.join(" ")))
        .map(|output| output.trim().to_owned())
}

impl Corpus {
    /// The corpus `name`, as a package of the workspace at `manifest` declares it.
    ///
    /// # Errors
    ///
    /// When no package or more than one declares it, when its declaration is malformed, or when `cargo metadata` fails.
    pub fn find(manifest: &Path, name: &str) -> Result<Self> {
        let metadata = Metadata::read(manifest, false)?;
        let suites = metadata.suites()?;
        let declaring: Vec<_> = suites
            .iter()
            .filter_map(|(package, conformance)| {
                conformance
                    .corpus
                    .get(name)
                    .map(|declaration| (*package, declaration))
            })
            .collect();
        let [(package, declaration)] = declaring.as_slice() else {
            let mut names: Vec<&str> = suites
                .iter()
                .flat_map(|(_, conformance)| conformance.corpus.keys().map(String::as_str))
                .collect();
            names.sort_unstable();
            names.dedup();
            let mut packages: Vec<&str> = declaring
                .iter()
                .map(|(package, _)| package.name.as_str())
                .collect();
            packages.sort_unstable();
            return Err(Error::new(format!(
                "the corpus `{name}` must be declared by one package, in `[package.metadata.conformance.corpus.{name}]`; it is declared by {packages:?}, and the workspace declares {names:?}"
            )));
        };
        let module = declaration
			.list
			.strip_prefix("src/")
			.and_then(|list| list.strip_suffix(".rs"))
			.map(|module| module.strip_suffix("/mod").unwrap_or(module).replace('/', "::"))
			.filter(|module| !module.is_empty() && module != "lib" && module != "main")
			.ok_or_else(|| Error::new(format!("the corpus `{name}`'s list, `{}`, must be a module of the suite's library, such as `src/{}.rs`", declaration.list, identifier(name))))?;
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

    /// Fetches the corpus at `revision`, a commit, tag or branch, into `target/` in the workspace root; replaces its vendored directory with the files its declaration takes, its licence file and a record; and writes its case list.
    ///
    /// # Errors
    ///
    /// When the corpus cannot be fetched at `revision`; when the declaration takes no file, names a licence file the repository does not have, takes a file at the record's path, or takes two files with the same case identifier; or when the files cannot be written.
    pub fn update(&self, revision: &str) -> Result<Update> {
        let checkout = self.checkout.as_path();
        let commit = remove(checkout)
            .and_then(|()| fs::create_dir_all(checkout))
            .map_err(failed(format!("preparing {}", checkout.display())))
            .and_then(|()| git(checkout, &["init", "--quiet"]))
            .and_then(|_| {
                git(
                    checkout,
                    &[
                        "fetch",
                        "--quiet",
                        "--depth",
                        "1",
                        &self.declaration.repository,
                        revision,
                    ],
                )
            })
            .and_then(|_| {
                git(
                    checkout,
                    &[
                        "-c",
                        "advice.detachedHead=false",
                        "checkout",
                        "--quiet",
                        "FETCH_HEAD",
                    ],
                )
            })
            .and_then(|_| git(checkout, &["rev-parse", "HEAD"]))?;
        let mut paths = Vec::new();
        walk(checkout, "", &mut paths);
        paths.sort();
        let files: Vec<File> = paths
            .iter()
            .filter(|path| {
                self.declaration
                    .include
                    .iter()
                    .any(|pattern| pattern::matches(pattern, path))
            })
            .map(|path| File {
                identifier: file_identifier(path),
                path: path.clone(),
            })
            .collect();
        let problem = |problem: String| {
            Err(Error::new(format!(
                "the corpus `{}` at {commit}: {problem}",
                self.name
            )))
        };
        if files.is_empty() {
            return problem(format!("no file matches {:?}", self.declaration.include));
        }
        if !paths.contains(&self.declaration.license_file) {
            return problem(format!(
                "there is no licence file `{}`",
                self.declaration.license_file
            ));
        }
        if let Some(file) = files
            .iter()
            .find(|file| file.path.eq_ignore_ascii_case(RECORD))
        {
            return problem(format!(
                "`{}` would replace the record, `{RECORD}`",
                file.path
            ));
        }
        let duplicate = files.iter().enumerate().find_map(|(index, file)| {
            files[..index]
                .iter()
                .find(|earlier| earlier.identifier == file.identifier)
                .map(|earlier| (earlier, file))
        });
        if let Some((earlier, file)) = duplicate {
            return problem(format!(
                "`{}` and `{}` would both be the case `{}`",
                earlier.path, file.path, file.identifier
            ));
        }
        let directory = self.package_directory.join(&self.declaration.directory);
        let list = self.package_directory.join(&self.declaration.list);
        let copied: Vec<&str> = files
            .iter()
            .map(|file| file.path.as_str())
            .chain(
                Some(self.declaration.license_file.as_str())
                    .filter(|license| !files.iter().any(|file| file.path == *license)),
            )
            .collect();
        remove(&directory)
            .and_then(|()| {
                copied.iter().try_for_each(|path| {
                    let target = directory.join(path);
                    fs::create_dir_all(
                        target
                            .parent()
                            .expect("a vendored file is in the corpus's directory"),
                    )
                    .and_then(|()| fs::copy(checkout.join(path), &target))
                    .map(drop)
                })
            })
            .and_then(|()| fs::write(directory.join(RECORD), self.record(&commit, files.len())))
            .and_then(|()| {
                fs::create_dir_all(
                    list.parent()
                        .expect("the list is in the suite's `src` directory"),
                )
            })
            .and_then(|()| fs::write(&list, self.list(&commit, &files)))
            .map_err(failed(format!("writing the corpus `{}`", self.name)))
            .map(|()| Update {
                corpus: self.name.clone(),
                package: self.package.clone(),
                repository: self.declaration.repository.clone(),
                revision: commit,
                file_count: files.len(),
                directory,
                list,
            })
    }

    fn command(&self, commit: &str) -> String {
        format!("cargo bake corpus:update {} --revision {commit}", self.name)
    }

    /// The record: where the files came from, at which revision, under which licence, and what was taken.
    fn record(&self, commit: &str, file_count: usize) -> String {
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
            command = self.command(commit),
            package = self.package,
            license = declaration.license,
            license_file = declaration.license_file,
            include = include.join(", "),
            list = declaration.list,
        )
    }

    /// The case list: the files, compiled in, and the hidden macro that appends their section to a suite's case list.
    fn list(&self, commit: &str, files: &[File]) -> String {
        let section = identifier(&self.name);
        let depth = Path::new(&self.declaration.list).components().count() - 1;
        let directory = format!(
            "{}{}",
            "../".repeat(depth),
            self.declaration.directory.trim_end_matches('/')
        );
        let mut entries = String::new();
        let mut cases = String::new();
        for (index, file) in files.iter().enumerate() {
            entries.push_str(&format!("\tCorpusFile {{\n\t\tidentifier: \"{}\",\n\t\tpath: \"{}\",\n\t\tcontents: include_str!(\"{directory}/{}\"),\n\t}},\n", file.identifier, file.path, file.path));
            cases.push_str(&format!(
                "\t\t\t\t{} => $crate::{}($crate::{}::FILES[{index}]),\n",
                file.identifier, self.declaration.case, self.module
            ));
        }
        let license = &self.declaration.license_file;
        let unlisted = if files.iter().any(|file| file.path == *license) {
            format!("[\"{RECORD}\"]")
        } else {
            format!("[\"{RECORD}\", \"{license}\"]")
        };
        format!(
            r#"// @generated by `{command}`, from the files vendored in `{directory_name}`; do not edit.

//! The corpus `{name}` as cases, one per vendored file, generated with the files.
//!
//! `FILES` holds each file, compiled in. The hidden macro `__{section}_corpus` appends the section `{section}`, a case per file made by `{case}`, to the arguments it is given, and invokes the macro named first with them, as a suite's case-list macro does with `$crate::__base_conformance::expand_cases`.

use crate::__base_conformance::CorpusFile;

/// Each vendored file, in the order of their paths.
pub static FILES: [CorpusFile; {file_count}] = [
{entries}];

#[doc(hidden)]
#[macro_export]
macro_rules! __{section}_corpus {{
	(($($callback:tt)*) $($arguments:tt)*) => {{
		$($callback)*! {{
			$($arguments)*
			{section} {{
{cases}			}}
		}}
	}};
}}

#[cfg(test)]
mod tests {{
	/// Every file vendored in `{directory_name}`, apart from the record and the licence file, as `/`-separated paths after `prefix`.
	fn walk(directory: &std::path::Path, prefix: &str, paths: &mut Vec<String>) {{
		for entry in std::fs::read_dir(directory).unwrap() {{
			let entry = entry.unwrap();
			let path = format!("{{prefix}}{{}}", entry.file_name().to_str().unwrap());
			if entry.file_type().unwrap().is_dir() {{
				walk(&entry.path(), &format!("{{path}}/"), paths);
			}} else {{
				paths.push(path);
			}}
		}}
	}}

	#[test]
	fn lists_every_vendored_file() {{
		let mut vendored = Vec::new();
		walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("{directory_name}"), "", &mut vendored);
		vendored.retain(|path| !{unlisted}.contains(&path.as_str()));
		vendored.sort();
		let listed: Vec<&str> = super::FILES.iter().map(|file| file.path).collect();
		assert_eq!(vendored, listed, "the files vendored in `{directory_name}` are not those listed; run `{command}`");
	}}
}}
"#,
            command = self.command(commit),
            directory_name = self.declaration.directory,
            name = self.name,
            case = self.declaration.case,
            file_count = files.len(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{file_identifier, identifier};

    #[test]
    fn names_cases_by_path() {
        assert_eq!(identifier("hpack-test-case"), "hpack_test_case");
        assert_eq!(file_identifier("nghttp2/story_00.json"), "nghttp2_story_00");
        assert_eq!(
            file_identifier("raw-data/story_31.json"),
            "raw_data_story_31"
        );
        assert_eq!(file_identifier("Story.Final.json"), "story_final");
        assert_eq!(file_identifier("00"), "_00");
        assert_eq!(file_identifier("a/b/C"), "a_b_c");
    }
}
