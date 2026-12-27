## v0.1.0

**Breaking changes**

- None: 0.1.0 is the first release, so no change below breaks a published version.

**Changes**

- The first release of `base-conformance`, shared scaffolding for conformance suites of protocol implementations, which holds no suite of its own. It has the case model and its interpreter, verdicts with nested reasons, transcripts, declared features and expected verdicts with strict grading, and the macro machinery that expands case lists into named tests. Behind features come the wire driver (`network`), carried over TLS (`tls`), the export of cases as JSON (`export`) and the runner as a library (`runner`). With it comes `bake-conformance`, Bake tasks that vendor a suite's upstream corpora and check its independence from the implementation it tests. Both require Rust 1.88 or later.
- Start the release notes with the first release's summary, and update bake-releases to 0.3.14. ([#17](https://github.com/base-rs/base-conformance/pull/17))
- Prepare base-conformance and bake-conformance for their first release, with crate documentation that shows how to write a suite, crates.io metadata and documentation of every feature. ([#16](https://github.com/base-rs/base-conformance/pull/16))
- Let a suite give its own commands' usage with the runner's, and refuse a routed run's --server before resolving its host. ([#15](https://github.com/base-rs/base-conformance/pull/15))
- Let a suite route clients under test to its cases itself, running each case on a connection the suite accepted while the runner keeps the run's records. ([#12](https://github.com/base-rs/base-conformance/pull/12))
- Record the user's decision that a WebSocket client connecting to one listener is routed natively by /cases, with Autobahn's URLs behind an option, in the WebSocket suite. ([#11](https://github.com/base-rs/base-conformance/pull/11))
- Name a server under test by a URL of its protocol's schemes, whose authority and request target reach the codec. ([#9](https://github.com/base-rs/base-conformance/pull/9))
- Name a case by its role and identifier, so that a server case and a client case may share one. ([#8](https://github.com/base-rs/base-conformance/pull/8))
- Split a transmission's encoded bytes every given number of bytes, so that a case need not count them. ([#7](https://github.com/base-rs/base-conformance/pull/7))
- Build every case in the generated listed_verdicts test. ([#6](https://github.com/base-rs/base-conformance/pull/6))
- Count one in the singular in what the runner and transcripts print. ([#5](https://github.com/base-rs/base-conformance/pull/5))
- Make the peer's wait for a client to connect a setting, `--client-connect-time-limit`, 10 s by default. ([#4](https://github.com/base-rs/base-conformance/pull/4))
- Record that the suites are Base's own ports and that the test peer moves onto base-scheduler. ([#3](https://github.com/base-rs/base-conformance/pull/3))
- Add the base-conformance scaffolding: the case model and interpreter, the wire driver, export, the runner library, and bake-conformance, with CI. ([#2](https://github.com/base-rs/base-conformance/pull/2))
- Propose base-conformance: shared scaffolding and Bake tasks for conformance suites that live with their protocols, each tested at the layer where incompatibilities are observed, following upstream. ([#1](https://github.com/base-rs/base-conformance/pull/1))
- Start base-conformance with a readme and licence. ([66af1f8](https://github.com/base-rs/base-conformance/commit/66af1f8be3b58b122564685c56da412847547c7c))
