# `base-conformance`

Shared scaffolding for conformance suites of wire-protocol implementations. The suites themselves live with their protocols: WebSocket first, then HPACK, HTTP/1 and HTTP/2 in base-http, and later QPACK and HTTP/3 in base-http and QUIC in base-quic.

A suite's test peer, written in Rust, plays the other end of a connection: it sends valid, invalid and adversarial input and grades the replies, as Autobahn|Testsuite does for WebSocket and h2spec for HTTP/2. The implementation under test is a client or server you supply, Base's or anyone's, tested at the layer where an incompatibility would be observed in practice: HPACK at its codec, and WebSocket and HTTP through the real client or server over a socket. This repository provides what every suite shares: the case model and its interpreter, the test peer's wire driver, verdicts and nested failure reasons, reporting and export, the macro machinery that expands case lists into named `#[test]` functions, the runner as a library, and `bake-conformance`, shared Bake tasks for updating vendored corpora and checking that a suite stays independent of the implementation it tests. It contains no suites, protocol cases or vendored corpora.

## Status

Proposed and accepted 2026-12-26, with all its questions decided by the user on 2026-12-26 or settled by following upstream, including that this repository holds only shared scaffolding and each suite lives in its protocol's repository. The [proposal](design/proposal.md) describes the interface under test, how cases are written, where the scaffolding and the suites live, importing Autobahn's and h2spec's cases, roadmap placement, and a path to formal verification in Lean.

The `base-conformance` crate has the case model, the interpreter and `Session`, verdicts with nested reasons, transcripts, declared features and expected verdicts with strict grading, and the macro machinery that expands a suite's case list into named tests. Its self-tests in `tests/echo/` define a small line-based echo protocol and a suite for it, which show how a suite is written. The `network` feature adds the wire driver: `ServerCase` runs a case against a server's address on the calling thread, and `ClientCase` gives a client under test a URL of its own and judges what it reports, with blocking sockets, split writes and timed transcripts; the `tls` feature carries both over rustls with the caller's configuration. Export, the runner library and `bake-conformance` are in progress.

## See Also

- [`base-scheduler-conformance`](https://github.com/base-rs/base-scheduler/tree/main/crates/conformance), the conformance pattern this follows: a suite is a crate in its protocol's workspace, owns its case list, and expands it into named tests.
- [Autobahn|Testsuite](https://github.com/crossbario/autobahn-testsuite), [h2spec](https://github.com/summerwind/h2spec) and [hpack-test-case](https://github.com/http2jp/hpack-test-case), whose cases and corpora the suites import.
