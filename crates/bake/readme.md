# `bake-conformance`

Bake tasks for conformance suites built on [`base-conformance`](https://github.com/base-rs/base-conformance), for each suite's repository to add to its private Bake package.

- `corpus:update NAME --revision REVISION` vendors an upstream corpus at a revision, as its suite declares it in `[package.metadata.conformance.corpus.NAME]`. It fetches the corpus into the target directory, replaces the vendored files with those the declaration takes, copies the licence file, writes a record of the repository, the commit, the licence and what was taken, and writes the committed case list: a generated module with each file compiled in, and a hidden macro that appends a case per file to the suite's case list. The list carries a self-test that checks it against the vendored directory. Nothing is fetched at build or test time, and no Git submodule is used.
- `conformance:check` checks that each suite in the workspace is independent of what it tests. It resolves the graph with all features through `cargo metadata`, then fails if a suite reaches a package it names in `[package.metadata.conformance]`, or if any other package depends on a suite except as a development dependency.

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
directory = "fixtures/hpack-test-case"
list = "src/hpack_test_case.rs"
case = "story"
```

`include` takes paths in the repository, where `*` matches any part of one component and `**` any number of components. `directory` and `list` are relative to the suite's manifest; `case` is the suite's function from a `base_conformance::CorpusFile` to its case. Then:

```sh
cargo bake corpus:update hpack-test-case --revision 8a1406e7d14bfcb6c046021f13cc15cfb162726d
cargo bake conformance:check
```

Each file's case is named after its path in the corpus, such as `nghttp2_story_00` for `nghttp2/story_00.json`, so that names are unique in the suite. The suite's case-list macro passes its arguments through the generated macro, as [`expand_cases!`](https://docs.rs/base-conformance/latest/base_conformance/macro.expand_cases.html) describes.

## Releases

See [releases.md](../../releases.md).

## Contributing

Open an issue or pull request on [GitHub](https://github.com/base-rs/base-conformance).
