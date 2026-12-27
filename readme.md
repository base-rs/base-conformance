# `base-conformance`

Shared scaffolding for conformance suites of wire-protocol implementations. The suites themselves live with their protocols: WebSocket first, then HPACK, HTTP/1 and HTTP/2 in base-http, and later QPACK and HTTP/3 in base-http and QUIC in base-quic.

A suite's test peer, written in Rust, plays the other end of a connection: it sends valid, invalid and adversarial input and grades the replies, as Autobahn|Testsuite does for WebSocket and h2spec for HTTP/2. The implementation under test is a client or server you supply, Base's or anyone's, tested at the layer where an incompatibility would be observed in practice: HPACK at its codec, and WebSocket and HTTP through the real client or server over a socket. This repository provides what every suite shares: the case model and its interpreter, the test peer's wire driver, verdicts and nested failure reasons, reporting and export, the macro machinery that expands case lists into named `#[test]` functions, the runner as a library, and `bake-conformance`, shared Bake tasks for updating vendored corpora and checking that a suite stays independent of the implementation it tests. It contains no suites, protocol cases or vendored corpora.

## Contents

The [documentation](https://docs.rs/base-conformance) describes the crate's interface, and its [guide](https://docs.rs/base-conformance/latest/base_conformance/guide/), Writing a Suite, also in [`context/writing-a-suite.md`](context/writing-a-suite.md), shows how a suite is built: the protocol, cases, case lists and test macros, grading, the wire driver, export, the runner and vendored corpora. The [proposal](design/proposal.md) records the design and how it was decided.

The `base-conformance` crate has the case model, the interpreter and `Session`, verdicts with nested reasons, transcripts, declared features and expected verdicts with strict grading, and the macro machinery that expands a suite's case list into named tests. Its self-tests in `tests/echo/` define a small line-based echo protocol and a suite for it, which show how a suite is written. The `network` feature adds the wire driver: `ServerCase` runs a case against a server named by its URL, of one of the protocol's schemes, or by its address, on the calling thread, and `ClientCase` gives a client under test a URL of its own and judges what it reports, over sockets that read with timeouts and write without blocking, with split writes and timed transcripts; the `tls` feature carries both over rustls with the caller's configuration. The `export` feature writes a suite's cases as JSON with a versioned schema, [`schema/export.json`](schema/export.json), each frame with the bytes the suite's reference encoder makes of it unless it depends on a capture. The `runner` feature is the runner as a library, from which each wire suite builds its binary: `run` against a server's URL or a client command, with declared features and an expectations file, writing a JSON Lines report, JUnit XML and transcripts; `Runner::clients`, a run of clients that the suite routes to its cases itself, on connections to one listener, with the same records; `list`; `export`; and `compare`, which maps cases to an upstream's report by origin. [`bake-conformance`](crates/bake/readme.md) has `conformance:corpus:update`, which vendors a corpus at a revision and writes its record and generated case list, and `conformance:check`, the independence check.

## Usage

A suite depends on `base-conformance` with the features it needs, and its repository's private Bake package on `bake-conformance`:

```sh
cargo add base-conformance --features network
cargo add --manifest-path bake/Cargo.toml bake-conformance
cargo bake --regenerate
```

See [Writing a Suite](context/writing-a-suite.md) for the protocol, cases, case lists and test macros, grading, the wire driver, export, the runner and vendored corpora, and the [`bake-conformance` readme](crates/bake/readme.md) for its tasks.

## Development

Install the [Bake launcher](https://github.com/base-rs/bake), then run `cargo bake test`. CI requires complete source-region coverage with all features and with none, `cargo bake test:coverage --all-targets true --all-features true` and `cargo bake test:coverage --all-targets true`, and builds the published crates with the declared minimum Rust version.

## Releases

<!-- bake-readme:releases:start -->

See [releases.md](releases.md) for the full release history.

<!-- bake-readme:releases:end -->

## Contributing

Open an issue or pull request on [GitHub](https://github.com/base-rs/base-conformance).

### Agent Context

Run `cargo bake agent:context:install` to install shared context and skills, then inspect `.agents/context/index.md`. Follow `.agents/implementation.md`, discover `design/*.md` before implementation, and use the installed design review skills.

## See Also

- [`base-scheduler-conformance`](https://github.com/base-rs/base-scheduler/tree/main/crates/conformance), the conformance pattern this follows: a suite is a crate in its protocol's workspace, owns its case list, and expands it into named tests.
- [Autobahn|Testsuite](https://github.com/crossbario/autobahn-testsuite), [h2spec](https://github.com/summerwind/h2spec) and [hpack-test-case](https://github.com/http2jp/hpack-test-case), whose cases and corpora the suites import.
