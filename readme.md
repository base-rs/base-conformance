# `base-conformance`

Shared conformance suites for implementations of wire protocols: WebSocket first, then HPACK, HTTP/1 and HTTP/2, and later QPACK, HTTP/3 and QUIC.

A test peer written in Rust plays the other end of a connection: it sends valid, invalid and adversarial input and grades the replies, as Autobahn|Testsuite does for WebSocket and h2spec for HTTP/2. The implementation under test is a client or server you supply, Base's or anyone's, tested at the layer where an incompatibility would be observed in practice: HPACK at its codec, and WebSocket and HTTP through the real client or server over a socket, started by the implementation's own `cargo test` or given to the runner as a black box in any language. Cases are values of one case model written in Rust, so they can be listed, compared with the originals and exported to a language-independent form; each cites the RFC section and requirement level it checks, and each runs as an ordinary named `#[test]`. Every case that applies runs in the ordinary test run; optional features are declared by the implementation. Upstream corpora are vendored, updated by a Bake task, and never fetched at build or test time.

## Status

Proposed 2026-12-26; not yet accepted, with its questions on case files, corpus case lists, optional features, feature granularity, the layer each suite tests, strict grading, the additions beyond upstream, publishing and the whole hpack-test-case corpus, and the principle that the suites follow upstream, decided by the user on 2026-12-26. There is no code yet. The [proposal](design/proposal.md) describes the interface under test, how cases are written, packaging, importing Autobahn's and h2spec's cases, roadmap placement, a path to formal verification in Lean, and its questions, all now decided or settled.

## See Also

- [`base-scheduler-conformance`](https://github.com/base-rs/base-scheduler/tree/main/crates/conformance), the conformance pattern this follows: suites own their case lists and macros expand them into named tests.
- [Autobahn|Testsuite](https://github.com/crossbario/autobahn-testsuite), [h2spec](https://github.com/summerwind/h2spec) and [hpack-test-case](https://github.com/http2jp/hpack-test-case), whose cases and corpora the suites import.
