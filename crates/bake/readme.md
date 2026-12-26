# `bake-conformance`

Bake tasks for conformance suites built on [`base-conformance`](https://github.com/base-rs/base-conformance), for each suite's repository to add to its private Bake package.

- `conformance:corpus:update NAME --revision REVISION` vendors an upstream corpus at a revision, as its suite declares it in `[package.metadata.conformance.corpus.NAME]`. It fetches the corpus into `target/` in the workspace root, byte for byte as committed, whatever Git's line-ending configuration or the repository's `.gitattributes` would convert, without the user's hooks or the variables by which its environment names a repository, such as `GIT_DIR`, so that, run from a hook or `git submodule foreach`, it does not touch the repository they name; replaces the vendored files in the suite's `fixtures/NAME` with those the declaration takes, unchanged; copies the licence file; writes a record of the repository, the commit, the licence and what was taken, and writes the committed case list: a generated module with each file compiled in, and a hidden macro that appends a case per file to the suite's case list. The list carries a self-test that checks it against the vendored directory, and is formatted as rustfmt formats it. Every file is checked before anything is written: each must be a regular file, not a symbolic link, named and written in UTF-8, as `include_str!` requires. The new directory and list are written beside the old directory, as `fixtures/.NAME.update` and `fixtures/.NAME.list.update`, and renamed into their places, the old directory moved aside to `fixtures/.NAME.previous` until both are and moved back if either cannot be. A failed update therefore leaves the vendored corpus and its list as they were, apart from the list's directory, if the update created it, and apart from a failure to remove the old directory once the new directory and list are in place, which the error names; the next update removes it. Nothing is fetched at build or test time, and no Git submodule is used.
- `conformance:check` checks that each suite in the workspace is independent of what it tests. It resolves the graph with all features through `cargo metadata`, then fails if a suite reaches a package it names in `[package.metadata.conformance]`, or if any other package depends on a suite except as a development dependency.

  The graph is the whole workspace's: every member's features are enabled and unified, so a package the suite reaches has every optional dependency that any member's feature enables. The check can therefore report a path that `cargo tree -p SUITE --all-features` does not show, which enables only the suite's own features. It errs towards failing on purpose: the suite does reach the forbidden package in a build of the workspace with that feature, such as `cargo test --workspace --all-features`. To read such a report, find the step on the path that is an optional dependency and the member or feature that enables it, for instance with `cargo tree --workspace --all-features -i PACKAGE -e features`; the path goes away when the package on it no longer has that dependency, or the suite no longer depends on that package. The suite's own features do not change it.

## Usage

Add the tasks to the suite repository's private Bake package:

```sh
cargo add --manifest-path bake/Cargo.toml bake-conformance
cargo bake --regenerate
```

Declare what each suite must not reach, and the corpora it vendors, in its manifest:

```toml
[package.metadata.conformance]
forbidden = ["base-http", "base-http-hpack"]

[package.metadata.conformance.corpus.hpack-test-case]
repository = "https://github.com/http2jp/hpack-test-case"
license = "MIT"
license-file = "LICENSE"
include = ["*/story_*.json"]
list = "src/hpack_test_case.rs"
case = "story"
```

The name is lowercase ASCII letters, digits and hyphens, starting with a letter, and the files are vendored in `fixtures/NAME` beside the suite's manifest. `include` takes paths in the repository, where `*` matches any part of one component and `**` any number of components; it and `license-file` are relative, without empty, `.` or `..` components. `list` is relative to the suite's manifest, a module of the suite's library under `src/`; `case` is the path of the suite's function from a `base_conformance::CorpusFile` to its case. An unknown key is refused. Then:

```sh
cargo bake conformance:corpus:update hpack-test-case --revision 8a1406e7d14bfcb6c046021f13cc15cfb162726d
cargo bake conformance:check
```

A revision is a full commit, a tag or a branch: Git cannot fetch an abbreviated commit. The case list is a section named after the corpus: its declared name with hyphens as underscores, such as `hpack_test_case` for `hpack-test-case`. Each file's case is named after its path in the corpus without its extension, its directories and stem joined by `_`, such as `nghttp2_story_00` for `nghttp2/story_00.json`, so that names are unique among the corpus's cases; the file's test is `hpack_test_case::nghttp2_story_00`. Both names are lower case, with `_` for anything other than a letter or digit, a leading `_` before a digit, and a trailing `_` after a Rust keyword or a lone `_`, such as `type_` for `type.json`. Two files with the same case name, or two corpora of a suite with the same section, are refused. The suite's case-list macro passes its arguments through the generated macro, as [`expand_cases!`](https://docs.rs/base-conformance/latest/base_conformance/macro.expand_cases.html) describes.

## Contributing

Open an issue or pull request on [GitHub](https://github.com/base-rs/base-conformance).
