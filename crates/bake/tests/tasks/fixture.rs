// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Workspaces and upstream repositories for the tasks to work on.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs a task by its command name in the project at `root`, returning its result or its error's message, which Bake gives after the task's name.
pub fn call(root: &Path, task: &str, arguments: &[&str]) -> Result<serde_json::Value, String> {
    let mut context = bake::Registry::discover().unwrap().context(root);
    context.call(task, arguments).map_err(|error| {
        let error = error.to_string();
        error.strip_prefix(&format!("{task}: ")).unwrap().to_owned()
    })
}

/// Writes a workspace at `root` of the packages given, each a name and the rest of its manifest after `[package]`.
pub fn workspace(root: &Path, packages: &[(&str, &str)]) {
    let members: Vec<String> = packages
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect();
    std::fs::write(
        root.join("Cargo.toml"),
        format!(
            "[workspace]\nmembers = [{}]\nresolver = \"3\"\n",
            members.join(", ")
        ),
    )
    .unwrap();
    for (name, manifest) in packages {
        package(root, name, manifest, "");
    }
}

/// Writes the package `name` at `root/name`, with its library's source.
pub fn package(root: &Path, name: &str, manifest: &str, library: &str) {
    std::fs::create_dir_all(root.join(name).join("src")).unwrap();
    std::fs::write(root.join(name).join("Cargo.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n{manifest}")).unwrap();
    std::fs::write(root.join(name).join("src/lib.rs"), library).unwrap();
}

/// Runs Git in `directory`, as the upstream's author, whatever the user's configuration converts.
pub fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args([
            "-c",
            "user.name=Upstream",
            "-c",
            "user.email=upstream@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.safecrlf=false",
        ])
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// An upstream repository with two commits, each a set of files, the second tagged `v2`. Its `.gitattributes` asks for every file to be checked out with CRLF line endings, which its files, with LF, must be vendored without. Beside the stories, it has files named awkwardly for Rust, a symbolic link, a file that is not UTF-8, and on Linux, one not named in UTF-8.
pub struct Upstream {
    pub path: PathBuf,
    pub first: String,
    pub second: String,
}

impl Upstream {
    pub fn new(root: &Path) -> Self {
        let path = root.join("upstream");
        std::fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "--quiet"]);
        let commit = |files: &[(&str, &str)], message: &str| {
            for (file, contents) in files {
                let file = path.join(file);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, contents).unwrap();
            }
            git(&path, &["add", "--all"]);
            git(&path, &["commit", "--quiet", "--message", message]);
            git(&path, &["rev-parse", "HEAD"])
        };
        std::fs::create_dir_all(path.join("links")).unwrap();
        std::os::unix::fs::symlink("../a/story_00.txt", path.join("links/link.txt")).unwrap();
        std::fs::create_dir_all(path.join("binary")).unwrap();
        std::fs::write(path.join("binary/story.txt"), b"story \xff\n").unwrap();
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::ffi::OsStrExt;
            std::fs::create_dir_all(path.join("bytes")).unwrap();
            let name = std::ffi::OsStr::from_bytes(b"\xff.txt");
            std::fs::write(path.join("bytes").join(name), "story\n").unwrap();
        }
        let first = commit(
            &[
                (".gitattributes", "* text eol=crlf\n"),
                ("0.txt", "story 0\n"),
                ("_.txt", "story _\n"),
                ("fn.txt", "story fn\n"),
                ("q\"\\.txt", "story q\n"),
                ("self.txt", "story self\n"),
                ("type.txt", "story type\n"),
                ("type_.txt", "story type_\n"),
                ("LICENSE", "The licence.\n"),
                ("README.md", "# Stories\n"),
                ("a/story_00.txt", "story a0\n"),
                ("a/story_01.txt", "story a1\n"),
                ("b/story_00.txt", "story b0\n"),
                ("b/notes.md", "Not a story.\n"),
                ("c/x-y.txt", "story\n"),
                ("c/x_y.txt", "story\n"),
            ],
            "First.",
        );
        let second = commit(&[("b/story_01.txt", "story b1\n")], "Second.");
        git(&path, &["tag", "v2"]);
        Self {
            path,
            first,
            second,
        }
    }
}

/// The corpus `stories` from `upstream`, as a suite's declaration with the given changes: a key and its value, replacing the default's or adding to it, or removing it when empty.
pub fn declaration(upstream: &Upstream, changes: &[(&str, &str)]) -> String {
    format!(
        "\n[package.metadata.conformance]\nforbidden = []\n{}",
        corpus("stories", upstream, changes)
    )
}

/// The corpus `name` from `upstream`, as its table in a suite's declaration, with the given changes, as [`declaration`] takes them.
pub fn corpus(name: &str, upstream: &Upstream, changes: &[(&str, &str)]) -> String {
    let mut entries = vec![
        (
            "repository",
            format!("{:?}", upstream.path.display().to_string()),
        ),
        ("license", "\"MIT\"".to_owned()),
        ("license-file", "\"LICENSE\"".to_owned()),
        ("include", "[\"*/story_*.txt\"]".to_owned()),
        ("list", "\"src/stories.rs\"".to_owned()),
        ("case", "\"story\"".to_owned()),
    ];
    for (key, value) in changes {
        match entries.iter_mut().find(|(existing, _)| existing == key) {
            Some(entry) => entry.1 = (*value).to_owned(),
            None => entries.push((key, (*value).to_owned())),
        }
    }
    let entries: Vec<String> = entries
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!("{key} = {value}\n"))
        .collect();
    format!(
        "\n[package.metadata.conformance.corpus.{name}]\n{}",
        entries.concat()
    )
}
