## Unreleased

**Breaking changes**

- None: 0.1.0 is the first release, so no change below breaks a published version.

**Changes**

- The first release of `base-conformance`, shared scaffolding for conformance suites of protocol implementations, which holds no suite of its own. It has the case model and its interpreter, verdicts with nested reasons, transcripts, declared features and expected verdicts with strict grading, and the macro machinery that expands case lists into named tests. Behind features come the wire driver (`network`), carried over TLS (`tls`), the export of cases as JSON (`export`) and the runner as a library (`runner`). With it comes `bake-conformance`, Bake tasks that vendor a suite's upstream corpora and check its independence from the implementation it tests. Both require Rust 1.88 or later.
