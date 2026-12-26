# Conformance testing

Proposed and accepted 2026-12-26. This note describes `base-conformance`, the shared scaffolding for conformance suites of Base's protocol implementations, and the suites built on it, which live with their protocols: WebSocket first, then HPACK, HTTP/1 and HTTP/2, and later QPACK, HTTP/3 and QUIC. It follows the user's direction of 2026-12-26: conformance testing is formalised across Base; the interface under test is a client or server the user supplies, Base's or anyone's; the cases are written in Rust; and formal verification in Lean is a later, separate track that this design leaves room for without committing to it. The user decided on 2026-12-26: [question 1](#open-questions), that `base-conformance` holds only shared tasks and scaffolding, no suites, and that each suite lives in its protocol's repository or a repository of its own; [question 3](#open-questions), case files, that cases are values of a shared case model written in Rust and that upstream corpora are vendored rather than depended on; question 11, that the corpus update task writes the committed case list; question 12, that no conformance run is opt-in, optional features are declared by the implementation, there are no Git submodules, and the whole hpack-test-case corpus is vendored and always run; question 5, that grading is strict, a missed `SHOULD` failing unless listed with a reason; question 15, on the additions flagged removable: HTTP implementations are checked for what they deliver, modelled on rack-conform, failures carry nested reasons under one fail verdict, and Origin cases, abuse-limit cases and the publishing gate are removed; question 2, that each suite tests at the layer where an incompatibility would be observed in practice; question 13, that features are one per extension or capability, without parameters; and, as a principle of the whole design, that the suites follow upstream and add Base's own judgement only where absolutely necessary. [Following upstream](#following-upstream), [where things live](#where-things-live), [writing cases](#writing-cases), [optional features](#optional-features-and-the-ordinary-run) and [corpora](#corpora) record these decisions. The user decided [question 10](#open-questions) the same day, that each crate is published to crates.io once it is usable. All [open questions](#open-questions) are now decided or settled: questions 6, 7, 8, 9 and 14 are settled by following upstream or decisions already made, question 4 is withdrawn, and the rest are decided by the user; none remains open.

In plain terms: today each protocol is checked by a different external tool. Autobahn|Testsuite checks WebSocket, h2spec checks HTTP/2 servers, and a JSON corpus checks HPACK decoders. Each tool plays the other end of a connection, sends crafted bytes, and grades what comes back. This project does the same in Rust, for every protocol, in one shape: a case is a short list of steps, what the test peer sends and what it accepts in reply, built as a Rust value that the peer interprets; a suite is a list of cases, kept as a crate beside the implementation of its protocol, with `base-conformance` supplying what every suite shares; and each suite tests at the layer where an incompatibility would be observed in practice: HPACK at its codec, fed header blocks and header lists, as its corpus defines it; WebSocket and HTTP through the implementation's real client or server over a socket, as Autobahn and h2spec do. The pattern is the one [`base-scheduler-conformance`](https://github.com/base-rs/base-scheduler/tree/cfa7cf32ba9c920e3ff332a3a0b2a0f74cb544db/crates/conformance) already uses for scheduler backends, where a suite owns its case list and a macro expands it into ordinary named `#[test]` functions, applied to wire protocols. In Ruby terms, it is closer to a `sus` shared context, such as async-http's `AProtocol`, which any protocol implementation includes to get the same behaviour tests, than to a separate tool run beside the test suite.

## Summary

- The suites follow upstream as it is: the RFCs, Autobahn's and h2spec's cases, and the corpora. Base adds its own judgement only where upstream is silent or something is absolutely necessary, and says why in each such place; [additions beyond upstream](#additions-beyond-upstream) lists every one. Decided by the user on 2026-12-26.
- `base-conformance` holds only shared tasks and scaffolding: the case model and its interpreter, the test peer's wire driver, verdicts and nested failure reasons, reporting and export, the macro machinery that expands case lists into named tests, the runner as a library, and a Bake task crate, `bake-conformance`, with the corpus update task and an independence check. It holds no suite, protocol case or vendored corpus. Each suite is a crate of its own beside its protocol's implementation, as `base-scheduler-conformance` is in base-scheduler's workspace: `base-http-websocket-conformance`, `base-http-hpack-conformance`, `base-http1-conformance` and `base-http2-conformance` in base-http, later `base-http-qpack-conformance` and `base-http3-conformance` in base-http and `base-quic-conformance` in base-quic. Decided by the user on 2026-12-26 ([question 1](#open-questions)).
- Each suite tests at the layer where an incompatibility would be observed in practice, by the implementation's peers on the wire or by the applications that use it, and says which layer and why. HPACK is tested at the codec: header blocks in and header lists out, and the reverse, as hpack-test-case defines it. WebSocket, HTTP/1 and HTTP/2 are tested at the wire, through the implementation's real client or server over a socket, as Autobahn and h2spec do, whether the implementation's own `cargo test` starts it on loopback or the runner is given its address or command. QPACK, QUIC and HTTP/3 are decided by the same rule when designed. There is no general sans-IO interface with a virtual clock. Decided by the user on 2026-12-26.
- Cases are values of one case model, defined once as Rust types: steps that send frames or raw bytes, advance time, and expect a frame, a close or an error, with accepted alternatives and the verdict each earns, plus the requirement referenced, the role and the origin. Rust is the syntax, with constructors, loops and computed values while a case is built, but the result is data the driver interprets. A case written as a function over the session is the fallback only, for a case that must react in ways the model cannot express. Decided by the user on 2026-12-26. Verdicts are graded as Autobahn grades them, with its failures as one: pass, non-strict, informational, unimplemented or fail. Each failure carries a nested reason, from the case to the step to the expectation that failed, with expected and observed values, as sus's nested expectations report them. Decided by the user on 2026-12-26.
- Because cases are data, they can be listed, printed with what they expect, compared with Autobahn's and h2spec's cases, and exported to a language-independent form generated from the Rust, for implementations in other languages or for checking against a Lean model.
- The test peer's frame encoding and decoding are its own reference model, written in the suite crate and independent of the implementation under test, so that a bug shared by both cannot cancel out. A suite never depends on a Base protocol implementation, even in the same workspace; the implementation depends on its suite only as a development dependency; and a shared Bake task checks this in each repository's CI.
- Each case is a named `#[test]`. An implementation lists, per applicable case, any verdict other than a pass it expects, with a reason; a listed case that starts passing fails until the list is corrected. Grading is strict: a non-strict verdict, a missed `SHOULD`, fails the test unless the implementation lists that case with a reason, as h2spec's strict mode does; a deviation from strict needs a stated good reason. Decided by the user on 2026-12-26 ([question 5](#open-questions)). Black-box runs write a JSON Lines report.
- No conformance run is opt-in: every case that applies runs in the ordinary `cargo test` or runner invocation, with no ignored tests, strict modes or variables that enable cases. Optional features, such as permessage-deflate or extended CONNECT, are declared by the implementation, one per extension or capability and without parameters; each suite defines what supporting a feature means, following upstream; declared features' cases are expected to pass, undeclared features' cases are reported unimplemented, and cases checking that an undeclared feature is declined always run. Decided by the user on 2026-12-26.
- Upstream corpora, such as hpack-test-case's stories, are vendored: committed copies with their source revision and licence, updated by a Bake task at a named revision, which also writes the committed list that makes each vendored file a named test. No crate depends on them, nothing fetches upstream data at build or test time, and no Git submodule is used. The whole hpack-test-case corpus, all 478 files, is vendored and runs in every ordinary run; the 18 static-table names no story uses get hand-written cases. Decided by the user on 2026-12-26 ([question 12](#open-questions)).
- Autobahn's and h2spec's cases are ported with attribution and their licences into the WebSocket and HTTP/2 suites, and the originals keep running beside the ports in base-http's CI until their verdicts agree, then remain as cross-checks.
- Placement: `base-conformance`'s scaffolding and the WebSocket suite in base-http land with the WebSocket milestone's step 2, beside Autobahn as base-http decided; the HPACK, HTTP/1 and HTTP/2 suites land in base-http in M7, with h2spec as the cross-check.
- Lean: requirement identifiers, cases as data, transcripts and the reference models are shaped so that an executable Lean model can later be checked against what each case accepts, judge recorded transcripts, and be tested differentially against implementations, as Cedar's verification-guided development does. Nothing here depends on Lean.

## Existing tools and what carries over

This section is background for the requirements that follow and states no requirement of its own.

**Autobahn|Testsuite** is the shared WebSocket conformance suite. Its `fuzzingclient` mode connects to a server under test and its `fuzzingserver` mode accepts connections from a client under test; in both, the implementation under test echoes every message. A client under test is driven by a small URL protocol: it asks `/getCaseCount`, connects to `/runCase?case=N&agent=A` once per case, and finally to `/updateReports` ([`fuzzing.py`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/fuzzing.py#L1111-L1135)). Cases are Python classes, 143 modules in [`case/`](https://github.com/crossbario/autobahn-testsuite/tree/9afe7cf359/autobahntestsuite/autobahntestsuite/case), in sections 1 to 7, 9, 10, 12 and 13, where 12 and 13 are permessage-deflate and are generated as families ([`case/__init__.py`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/__init__.py)). A case sends frames and records what it receives, then compares the record with lists of acceptable records per verdict, and the close with a set of acceptable close codes. [Case 5.1](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/case5_1.py) sends a ping in two fragments and expects a close with 1002 by the peer, clean or not; [case 6.4.1](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/case6_4_1.py) sends invalid UTF-8 in the second of three fragments, with a one-second wait between them, and grades failing after the second fragment as OK and failing only after the third as NON-STRICT. The verdicts are `OK`, `NON-STRICT`, `WRONG CODE`, `UNCLEAN`, `FAILED BY CLIENT`, `INFORMATIONAL`, `UNIMPLEMENTED` and `FAILED` ([`case.py`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/case.py#L24-L33)). It is Apache-2.0 licensed. It runs only on Python 2.7: its maintainer declined a Python 3 port for lack of resources in [issue #104](https://github.com/crossbario/autobahn-testsuite/issues/104) (2020), noting that the suite's behaviour should stay constant, and the recommended Docker image is a "frozen image" pinned to PyPy 7.3.11 (Python 2.7.18) on Debian Bullseye with OpenSSL 1.1, with a warning not to upgrade it ([`docker/Dockerfile`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/docker/Dockerfile)). The repository is maintained, with CI and memory work in November 2026, but on that runtime.

**h2spec** checks HTTP/2 servers against [RFC 7540](https://www.rfc-editor.org/rfc/rfc7540.html) and [RFC 7541](https://www.rfc-editor.org/rfc/rfc7541.html), and its `h2specd` command checks clients. It is written in Go, MIT licensed, and its last release is [2.6.0, of 2020-08-04](https://github.com/summerwind/h2spec/releases/tag/v2.6.0); the last commit is of 2022-06-25. Cases are Go code grouped by RFC section, each with a description and the requirement it checks, such as [6.9.2](https://github.com/summerwind/h2spec/blob/master/http2/6_9_2_initial_flow_control_window_size.go)'s "The endpoint MUST adjust the size of all stream flow-control windows." Cases about `SHOULD` requirements are marked strict and run only with `--strict` ([README](https://github.com/summerwind/h2spec#strict-mode), [`spec.go`](https://github.com/summerwind/h2spec/blob/master/spec/spec.go)). Its verifiers accept alternatives: a stream error passes on `RST_STREAM` or `GOAWAY` with one of the listed codes, or on the connection closing ([`verifier.go`](https://github.com/summerwind/h2spec/blob/master/spec/verifier.go)). The server under test answers `GET /` and `POST /` with 200 and a non-empty body. It writes a JUnit report with `--junit-report`. It predates [RFC 9113](https://www.rfc-editor.org/rfc/rfc9113.html), which obsoleted RFC 7540 in 2022 and changed, among others, field validation and the priority scheme.

**hpack-test-case** is a JSON corpus: `raw-data` holds stories of header lists, and each other directory holds the same stories as one implementation encoded them; a decoder under test decodes each story's cases in order, sharing one compression context ([README](https://github.com/http2jp/hpack-test-case#json-format)). It is MIT licensed. `base-http-hpack` already imports four stories of every directory, unchanged, with an ignored test for the whole 66 MB corpus from a checkout ([`fixtures/readme.md`](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/crates/hpack/tests/fixtures/readme.md), [`hpack_test_case.rs`](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/crates/hpack/tests/hpack_test_case.rs)). This is already conformance testing from data, and it already runs as ordinary Rust tests.

**The QUIC interop runner** runs implementations packaged as Docker images against each other through a network simulator, passing the test case in a `TESTCASE` environment variable; an implementation that does not support a case must exit with status 127, so that new cases can be added without breaking existing implementations ([README](https://github.com/quic-interop/quic-interop-runner#building-an-endpoint)). It tests interoperability between pairs rather than conformance of one endpoint against a scripted peer, and its simulator covers loss and delay.

**rack-conform** is the user's own prior art, for Ruby: a conformance suite for Rack servers, MIT licensed ([repository](https://github.com/socketry/rack-conform/blob/f7b96a7d7fa40566775dd530a19b7b49bcdef1ac)). Its readme states the gap it fills: "nothing is really testing that servers behave correctly given a certain response from an application. That's what this test suite is for: to check that servers do the 'correct' thing given a specific response from an application." The server under test runs the suite's own application, [`config.ru`](https://github.com/socketry/rack-conform/blob/f7b96a7d7fa40566775dd530a19b7b49bcdef1ac/config.ru), whose [`Application`](https://github.com/socketry/rack-conform/blob/f7b96a7d7fa40566775dd530a19b7b49bcdef1ac/lib/rack/conform/application.rb) chooses a response by request path: `/echo` streams the request body back, `/headers` and `/cookies` set the fields the request's JSON body names, `/streaming/body`, `/streaming/enumerator` and `/streaming/hijack` produce bodies written in pieces, `/websocket/echo` upgrades and echoes, and `OPTIONS *` is answered specially. The server is started by a command and reached at an endpoint, [`RACK_CONFORM_SERVER` and `RACK_CONFORM_ENDPOINT`](https://github.com/socketry/rack-conform/blob/f7b96a7d7fa40566775dd530a19b7b49bcdef1ac/lib/rack/conform/server.rb), and each test, a sus file under [`test/`](https://github.com/socketry/rack-conform/blob/f7b96a7d7fa40566775dd530a19b7b49bcdef1ac/test/rack/conform), sends a request with async-http and checks the status, fields and body the client receives. Its readme's "Servers Tested" table records each server's broken features, and CI runs the suite against Falcon, Puma, Unicorn, Thin, Pitchfork, Passenger and WEBrick across Rack versions. It judges a response as the client decodes it, so framing such as chunking is checked only insofar as the client accepts it.

**`base-scheduler-conformance`** is the pattern in Base ([readme](https://github.com/base-rs/base-scheduler/blob/cfa7cf32ba9c920e3ff332a3a0b2a0f74cb544db/crates/conformance/readme.md)). It is a crate of its own in base-scheduler's workspace, at `crates/conformance`; it depends on `base-scheduler`, the interface its backends implement, and each backend, such as `base-scheduler-tokio`, depends on it as a development dependency ([`crates/tokio/Cargo.toml`](https://github.com/base-rs/base-scheduler/blob/cfa7cf32ba9c920e3ff332a3a0b2a0f74cb544db/crates/tokio/Cargo.toml)). A backend invokes a suite macro in a module and supplies a runner function; the conformance crate owns each suite's case list, so updating the dependency adds new cases to every backend; each expansion produces separate `#[test]` functions through [`__conformance_test_cases!`](https://github.com/base-rs/base-scheduler/blob/cfa7cf32ba9c920e3ff332a3a0b2a0f74cb544db/crates/conformance/src/test_cases.rs); the runner creates a fresh isolated fixture per case, enforces a deadline, cleans up and propagates panics; unsupported capabilities are never presented as passing; and [`tests/rejection.rs`](https://github.com/base-rs/base-scheduler/blob/cfa7cf32ba9c920e3ff332a3a0b2a0f74cb544db/crates/conformance/tests/rejection.rs) runs the suites against intentionally broken implementations to show that they reject violations. base-http's [behaviour suites](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/fixtures.md#behaviour-suites) apply the same rule: "A suite whose assertions cannot fail checks nothing."

The following carry over:

- From Autobahn and h2spec: the layer, the implementation's real client or server reached over a socket, with real waits and timeouts as each case sets them.
- From Autobahn: echo as the application behaviour in both roles; graded verdicts, with non-strict for behaviour that conforms but is not the best the RFC allows; acceptable alternatives per verdict; and its client URL protocol, so a client that already runs against `fuzzingserver` runs here unchanged.
- From h2spec: cases grouped by RFC section, each quoting its requirement; `SHOULD` cases distinguished from `MUST` cases; verifiers that accept every outcome the RFC allows.
- From h2specd: a client under test is a command run once per case, with that case's URL appended, its exit status not consulted ([`specd.go`](https://github.com/summerwind/h2spec/blob/master/spec/specd.go#L155-L190)).
- From rack-conform: the server under test hosting the suite's own application, which produces specific responses, so the suite can check what reaches the wire and what an application receives; and a record of known failures per implementation.
- From `base-scheduler-conformance`: suites owning their case lists, macros expanding to named tests, runners creating fresh fixtures, and self-tests against broken implementations.

The following do not carry over:

- A runtime frozen in a container: the suites are crates, built and run by `cargo`.
- h2spec's strict mode, which runs `SHOULD` cases only when asked, and Autobahn's inference of a feature's support from whether it was negotiated. Here every applicable case runs, and support is declared.
- The interop runner's exit status 127 for an unsupported case: support is declared instead, and h2specd, the upstream for HTTP clients, does not consult a client's exit status.
- h2spec's RFC 7540 numbering as the primary reference; cases cite RFC 9113 and keep h2spec's identifier as their origin.
- A separate report as the only result. Each case is a test the implementation's own CI runs.
- Cases whose expectations exist only while they run. Autobahn's cases set their acceptable records in code as they run, and h2spec's expectations are Go code, so neither can show what a case accepts without running it. Here a case is data and can be printed, compared and exported before it runs.

## Following upstream

Decided by the user on 2026-12-26, as a principle of the whole design. In the user's words: "I think we should avoid having opinions unless absolutely necessary. So in the case of the 478 files / stories, just doing what upstream has makes sense to me."

### Requirement

**Upstream decides.** The suites follow upstream as it is:

- the specifications in force, the RFCs and the IANA registries they create, with each requirement at the level its RFC gives it;
- the established suites, Autobahn|Testsuite for WebSocket and h2spec and h2specd for HTTP/2, with each case's steps, accepted alternatives and verdicts as upstream has them, and their ways of reaching an implementation;
- the corpora, hpack-test-case, RFC 7541's examples and later qifs, whole, unchanged, and used as their own documentation describes.

**Base's judgement only where needed.** The design adds a rule, a case or a verdict of its own only where upstream is silent or where something is absolutely necessary. Each such place says so, and why, in a note beginning "Beyond upstream", and [the list below](#additions-beyond-upstream) collects them all; an addition missing from the list is an error in this design. A case written from an RFC's text where no upstream suite has one, such as HTTP/1's cases from RFC 9112, follows upstream: the requirement is the RFC's, and only its encoding as a case is Base's.

**Where upstreams disagree, the specification in force decides.** h2spec checks RFC 7540, which RFC 9113 obsoleted; where they differ, a ported case follows RFC 9113 and records the difference and its source. Beyond upstream, necessary: without a rule, a conflict between upstreams has no answer.

### Rationale

The user decided on 2026-12-26 to avoid opinions unless absolutely necessary. A suite that adds its own opinions tests Base's preferences rather than conformance, and gives an implementation outside Base no reason to accept its verdicts. Upstream's cases and corpora carry what many implementations learned, and are the references the cross-check compares against anyway. Requiring each addition to state its reason keeps them few and makes each one reviewable.

### Scope

Every suite built on `base-conformance`, wherever it lives, and every case, verdict rule and corpus in them.

### Validation

Every case's origin names its upstream: an RFC section, an Autobahn or h2spec identifier, or a corpus file. A case or rule whose origin is Base carries its "Beyond upstream" reason, and each suite's listing counts these. Inspect [the list below](#additions-beyond-upstream) against the text.

### Additions beyond upstream

Re-examined on 2026-12-26 under the principle. "Necessary" additions stay, with their reason. Those flagged removable were decided by the user the same day, [question 15](#open-questions): two are kept, as the table records, and three are removed, the WebSocket Origin cases, the HTTP/2 abuse-limit cases and the publishing gate, which belong to each implementation's own tests or to the user's decision on publishing, not to conformance.

| Where | Addition | Status | Why |
| --- | --- | --- | --- |
| [Interface](#the-interface-under-test) | The layer each suite tests. | Decided by the user, and following upstream | HPACK's codec layer is the one hpack-test-case defines; the wire layer is the one Autobahn, h2spec and h2specd use. The first draft's sans-IO in-process form, an addition of Base's own, is dropped. |
| [Interface](#the-interface-under-test) | What an HTTP implementation delivers: a server hosting the suite's conform application, checked for what reaches the wire, including framing such as chunking; a client reporting what its application received. | Decided by the user, [question 15](#open-questions) | Modelled on rack-conform, the user's prior art. Incompatibilities are observed by the applications that use an implementation as well as by its peers, which is the layer rule; each conform route's case cites the RFC requirement it checks. |
| [Writing cases](#writing-cases) | One fail verdict for every suite, with Autobahn's `FAILED`, `WRONG CODE`, `UNCLEAN` and `FAILED BY CLIENT` as one, and a nested reason on every failure. | Decided by the user, [question 15](#open-questions) | They are all failures; the reason says why, as sus's nested expectations do, and a ported case's reason names Autobahn's grade. |
| [Writing cases](#writing-cases) | Self-tests of each case against deliberately broken endpoints. | Necessary | They show each case can fail. They are internal to the suites and change no verdict an implementation receives. |
| [Optional features](#optional-features-and-the-ordinary-run) | Declared features, no opt-in runs, undeclared features' cases reported unimplemented, features without parameters. | Decided by the user | Autobahn infers support from negotiation instead; the user chose declarations. |
| [Optional features](#optional-features-and-the-ordinary-run) | A filtered run's report marked partial. | Necessary | Without it, a run restricted by name looks like a full one, which would undo in the report the decision that nothing is opt-in. |
| [Optional features](#optional-features-and-the-ordinary-run) | Cases that an undeclared feature is declined. | Following upstream | Autobahn's section 3 already fails a frame with a reserved bit set when no extension defines it; the others are RFC 7692 §5's and RFC 8441 §3's requirements, written as cases. |
| [Corpora](#corpora) | Hand-written cases for the 18 static-table names no hpack-test-case story uses. | Decided by the user | hpack-test-case is silent on them; the cases are written from RFC 7541's Appendix A. |
| [Reporting](#reporting-and-integration) | The expectations list, each entry with a reason; a listed case that passes failing; strict grading of non-strict verdicts. | Decided by the user, [question 5](#open-questions) | Needed so that an implementation with a known failure or a missed `SHOULD` can run every case in its ordinary CI without opting any out. Upstreams disagree on whether a missed `SHOULD` fails; the user chose h2spec's strict behaviour. |
| [Importing](#importing-autobahn-and-h2spec) | Cases written from RFC text where Autobahn and h2spec are silent: RFC 6455 §4's handshake requirements, close codes from the IANA registry, RFC 9113's changes, and RFC 8441. | Following upstream | The requirements are the RFCs'; each case cites its section. |
| [Following upstream](#following-upstream) | Where a suite and the specification in force disagree, the specification decides. | Necessary | A conflict between upstreams needs an answer. |
| [Where things live](#where-things-live) | The independence rules for a suite sharing a workspace with its implementation, and the `conformance:check` task that enforces them. | Necessary | With the suite one line of a manifest away from the implementation, a shared bug could otherwise enter by an accidental dependency. |

Corrected in this revision to follow upstream, for the record: Autobahn's case 9 is graded as Autobahn grades it, with its durations recorded, instead of informational; HTTP clients are run as h2specd runs them, replacing a `CONFORMANCE_CASE` variable and exit status 127 taken from the interop runner; TLS is given in the runner configuration as h2spec's `--tls` flag and Autobahn's `wss://` URLs give it, with no in-process TLS form; and the proposal to move base-http's WebSocket fuzz oracle onto the suite's model is withdrawn, since nothing requires it.

## Purpose and scope

### Requirement

The suites built on `base-conformance` check that one implementation of a wire protocol, a client or a server, behaves as the protocol's specification requires, when its peer is a scripted test peer that sends valid, invalid and adversarial input and judges the replies. It covers, in this order: WebSocket ([RFC 6455](https://www.rfc-editor.org/rfc/rfc6455.html), with permessage-deflate, [RFC 7692](https://www.rfc-editor.org/rfc/rfc7692.html)); HPACK ([RFC 7541](https://www.rfc-editor.org/rfc/rfc7541.html)); HTTP/1.1 message syntax and framing ([RFC 9112](https://www.rfc-editor.org/rfc/rfc9112.html)); HTTP/2 ([RFC 9113](https://www.rfc-editor.org/rfc/rfc9113.html), with extended CONNECT, [RFC 8441](https://www.rfc-editor.org/rfc/rfc8441.html)); and later QPACK ([RFC 9204](https://www.rfc-editor.org/rfc/rfc9204.html)), HTTP/3 ([RFC 9114](https://www.rfc-editor.org/rfc/rfc9114.html)) and QUIC ([RFC 9000](https://www.rfc-editor.org/rfc/rfc9000.html)).

The following are out of scope:

- **Performance.** No case's verdict depends on throughput, latency or memory. A case may record a duration or a compression ratio as informational, as Autobahn's case 9 and case 12 reports do, but benchmarks stay with each implementation, such as base-http's [WebSocket benchmark](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/websocket.md#conformance-interoperability-and-performance-evidence).
- **Randomised fuzzing.** Cases are fixed and reproducible. Coverage-guided fuzzing stays in each implementation's `fuzz/` targets. The suites' reference models could be reused by those targets as oracles, but this design proposes no change to them ([question 4](#open-questions)).
- **Behaviour that needs a simulated network.** QUIC loss recovery, congestion control, pacing, migration and anything else that depends on loss, reordering or delay of datagrams are tested by the simulation the [QUIC design](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/http3.md#validation-1) requires of base-quic, and by the QUIC interop runner. A QUIC suite here is limited to cases that a scripted peer can judge on a lossless path.
- **Interoperability between pairs of implementations.** Running Base against curl, nghttp2, async-websocket or quinn remains each milestone's interoperability evidence. Conformance against a scripted peer and interoperability with real peers find different errors.
- **TLS itself**, which rustls tests, and **HTTP semantics above framing**, such as caching or content negotiation, which no scripted peer can judge without an application contract.
- **Contracts of Rust interfaces**, such as body traits or scheduler capabilities, which base-http's behaviour suites and `base-scheduler-conformance` test.

### Rationale

The user asked for conformance testing to be formalised across Base, with the interface under test a supplied client or server. Excluding performance and fuzzing keeps every verdict deterministic and every failure reproducible from its case name. QUIC's recovery behaviour can only be judged statistically, or against a simulator that shapes traffic, which is a different tool.

### Scope

`base-conformance`'s scaffolding, the suites built on it in base-http and base-quic, and what Base's design notes cite them as evidence for.

### Validation

Inspect each suite's case list: every case has a verdict that depends only on what was exchanged, its order, and the waits and timeouts the case states, as upstream's do, never on throughput or latency measurements.

## The interface under test

Decided by the user on 2026-12-26, closing [question 2](#open-questions). In the user's words: "conformance testing should operate at the layer that's likely to catch incompatibilities that would be experienced by a public facing user. The level of the test, in other words, will depend on the nature of what kind of conformance is expected. For HPACK, this is probably different (lower level) than WebSockets." The term "public facing user" was the user's and provisional: "public facing user might be the wrong term, but that makes sense to me." This design therefore states the rule as the layer where an incompatibility would be observed in practice.

### Requirement

**Each suite tests at the layer where an incompatibility would be observed in practice,** by the implementation's peers on the wire or by the applications that use it. The level depends on the kind of conformance expected, and each suite's documentation says which layer it tests and why.

| Suite | Layer | Why |
| --- | --- | --- |
| HPACK | The codec: header blocks in and header lists out, under the table size acknowledged before each block; header lists in and header blocks out. | HPACK has no wire of its own. An incompatibility shows as a header list decoded wrongly, or a block another decoder cannot read, and hpack-test-case defines exactly this layer: stories of blocks and the lists they decode to, and raw stories to encode. h2spec's `hpack/` cases, which reach HPACK through an HTTP/2 server, belong to the HTTP/2 suite. |
| WebSocket | The wire: the implementation's real server or client, over a socket. | Peers meet the opening handshake, frames and close on the wire, and Autobahn tests there. |
| HTTP/1 and HTTP/2 | The wire, likewise. | h2spec and h2specd test HTTP/2 there. HTTP/1 has no upstream suite, and framing and smuggling incompatibilities are observed on the wire. |
| QPACK, QUIC and HTTP/3 | Decided when each is designed, by the same rule. | — |

**The codec layer, for HPACK.** The implementation supplies a decoder and an encoder through two small traits. A sketch:

```rust,ignore
/// A decoder under test. Blocks are decoded in order and share one dynamic table.
pub trait HpackDecoder {
    /// The table size the encoder may use, as acknowledged in SETTINGS_HEADER_TABLE_SIZE before the next block.
    fn set_table_size_limit(&mut self, size: usize);
    /// Decodes one header block into its fields, in order, or fails.
    fn decode(&mut self, block: &[u8]) -> Result<Vec<Field>, DecodeError>;
}

/// An encoder under test, one per encoder configuration the runner supplies.
pub trait HpackEncoder {
    fn encode(&mut self, fields: &[Field]) -> Vec<u8>;
}
```

The suite uses them as hpack-test-case's README says: each story's blocks are decoded in order in one context and compared with its header lists, and each raw story is encoded and the result decoded by the suite's reference decoder. RFC 7541's examples and the hand-written cases run the same way. The codec suite needs no socket, clock or scheduler, runs in the implementation's `cargo test`, and runs under Miri where the implementation has no foreign calls.

**The wire layer, for WebSocket, HTTP/1 and HTTP/2.** The implementation under test is its real server or client, with its own I/O, buffering, timers and, where it speaks TLS, its TLS.

- **A server** is given as an address. In the implementation's `cargo test`, the suite macro's runner function starts the real server on loopback for each case, returns its address, and stops it afterwards, as `base-scheduler-conformance`'s runners create a fresh fixture per case. For the runner binary, the address is in its configuration, with server name, ALPN and a trust root when it speaks TLS.
- **A client** is reached as upstream reaches one. A WebSocket client uses Autobahn's URL protocol, so a client written for `fuzzingserver` runs unchanged. An HTTP client is a command, run once per case with that case's URL appended as its last argument, each case on its own port, as h2specd's `--exec` runs it ([`specd.go`](https://github.com/summerwind/h2spec/blob/master/spec/specd.go#L155-L190)); its exit status is not consulted, as h2specd does not. In `cargo test`, the runner function is given the case's URL and runs the real client against it. Either way, a client is started only for cases that apply to it.
- **The network driver** is the test peer's side of the socket: blocking `std::net` sockets on its own thread, and rustls's blocking stream for TLS. It needs no scheduler, and the implementation runs on whatever runtime its runner starts. Amended in the implementation on 2026-12-27, after review, and accepted by the user on 2026-12-27 "for now": the sockets read with timeouts but write without blocking, reading what the implementation sends whenever the socket takes no more, except in the TLS handshake, whose writes wait no longer than its time, and TLS drives rustls's connection directly rather than through its blocking stream, which reads and writes behind its caller. A blocking write deadlocks against an implementation that writes before it reads, as an echo of a large message does, once both sides' buffers fill.
- **Time is real.** A case's waits and timeouts are real durations, as Autobahn's and h2spec's are; h2spec's default timeout is two seconds. A case that needs its input to arrive in pieces writes each piece separately, with `TCP_NODELAY` set, and waits between them where the case says, as Autobahn's cases do; the implementation may still read the pieces coalesced.

Above the transport, each wire suite defines the application the implementation runs, since a peer can judge a server only through what its application does:

- WebSocket: in both roles the application echoes every message, as Autobahn's does. A client is given the authority and path to open, which for Autobahn's cases is `/runCase?case=N&agent=A`.
- HTTP/1 and HTTP/2 servers: the suite's conform application, modelled on rack-conform's. It answers `GET /` and `POST /` with 200 and a non-empty body, as h2spec requires, and has routes, chosen by path as rack-conform's are, that produce specific responses: an echo of the request body; given fields, including repeated ones such as `set-cookie`; bodies written in pieces with flushes between them, which an HTTP/1.1 server must frame, as chunked or delimited by the connection's close; trailers; an empty body; and the responses to `HEAD` and `OPTIONS *`. The suite checks what reaches the wire, framing included, such as that a streamed body is validly chunked ([RFC 9112 §7.1](https://www.rfc-editor.org/rfc/rfc9112.html#section-7.1)) and that trailers arrive in its trailer section ([§7.1.2](https://www.rfc-editor.org/rfc/rfc9112.html#section-7.1.2)), as well as the response the application meant to send. The application is defined by the suite as data, a response per route, and the implementation's runner hosts it through a small adapter to the implementation's own application interface, as `config.ru` adapts rack-conform's application to Rack; an implementation in another language implements the same routes for the runner binary.
- HTTP clients: the suite's peer is a server that sends specific responses, such as chunked bodies, trailers, interim 1xx responses or invalid framing, and the client reports what its application received: the response head, the body, the trailers, or an error. In `cargo test`, the runner function returns that observation; a client command writes it to standard output as one JSON object in a schema the suite defines. A case checks what the client delivers, not only what it sends, such as that a client fails on invalid chunked framing rather than delivering a truncated body as complete.

Decided by the user on 2026-12-26, [question 15](#open-questions), in the user's words: "I don't have a strong opinion about this but IIUC, validating the response (including chunking) makes sense, e.g. see rack-conform that I created for Ruby." Checking what an HTTP implementation delivers stays within [the layer rule](#the-interface-under-test): an incompatibility is observed by the applications that use the implementation as well as by its peers, and rack-conform exists because servers can mishandle an application's response while their peers see valid bytes. Each conform route's case cites the RFC requirement it checks, so the routes follow upstream's requirements, and none is added without a case.

**No in-process form of the wire suites.** The first draft's sans-IO interface, an endpoint fed bytes and a virtual clock, is not a requirement of any suite, and a wire suite does not offer it even as a convenience: it would test a layer below the one where incompatibilities are observed, and it would be an addition of Base's own that upstream does not need. An implementation's sans-IO core, such as base-http's WebSocket `wire` module or HTTP/2 core, remains tested by that implementation's own unit and fuzz tests.

### Rationale

The user decided on 2026-12-26 that conformance is tested at the layer where an incompatibility would be observed in practice, and that the layer depends on the kind of conformance expected. For HPACK that is lower than for WebSocket: HPACK's conformance is a codec's, and its upstream corpus tests a codec. For WebSocket and HTTP it is the connection a peer meets, which is also where Autobahn, h2spec and h2specd test, and the only layer at which their verdicts can be compared with the ports', since they reach an implementation only over a socket. Testing through the real client or server also covers what a sans-IO core cannot: the implementation's I/O, buffering, timers and TLS.

What the first draft's in-process form gave, and is lost for the wire suites:

- **Determinism.** Timed cases take real time and depend on scheduling, as Autobahn's do: a case that waits a second waits a second, and a loaded machine can change an outcome near a timeout. Upstream's timeouts are kept as they are.
- **Chosen byte splits.** The peer can send pieces separately but cannot force the implementation to read them separately, so splits are no longer exhaustively tried.
- **Miri.** Miri does not support the socket calls a wire run needs, so only the HPACK codec suite runs under it.
- **A differential harness interface** for the [Lean path](#the-lean-path), which that section now describes.

Each loss is a property of the layer, and the same for Autobahn and h2spec; the implementation's own tests keep these properties for its sans-IO core.

### Scope

The HPACK suite's codec traits; the core's network driver and target types; each wire suite's runner function and application definition, including the HTTP suites' conform application and the client observation schema.

### Validation

Every suite's self-tests run each case against the suite's own reference implementation at its layer: the reference codec for HPACK, and the reference server and client over loopback for the wire suites. Inspect each suite's documentation for its stated layer and reason. Inspect the core for clock reads and I/O outside the network driver. Run the HPACK self-tests under Miri.

## Writing cases

Decided by the user on 2026-12-26, as [question 3](#open-questions) records: cases are values of a shared case model, written in Rust.

### Requirement

**The case model.** The core defines the case model once, as Rust types, and each suite adds its protocol's frames and observations to it. A case is a value of these types:

- **Identifier.** A name, unique in its suite, used as the generated test's name.
- **Reference.** The document and section it checks, such as RFC 6455 section 5.5, the requirement's text, and its level, `MUST`, `SHOULD` or `MAY`, as RFC 2119 defines them. A case checking behaviour no requirement states, such as a close reason's echo, is informational.
- **Role.** Whether the implementation under test is the server or the client. Suites generate server and client tests separately.
- **Origin.** Base, or the imported case it ports, such as Autobahn 5.1 or h2spec `http2/6.9.2/1`.
- **Feature.** The optional feature it needs, if any, such as permessage-deflate, or the feature it checks is declined when the implementation does not declare it, as [optional features](#optional-features-and-the-ordinary-run) describes.
- **Steps.** What the test peer does and what it accepts, in order.

The steps are:

- open the connection with the suite's own handshake, or send a handshake written out in the case;
- send a frame built field by field, including invalid values, or raw bytes, optionally split at given points;
- wait a duration;
- close the sending direction;
- expect a frame, a message, a close with one of a set of codes, a stream or connection error with one of a set of codes, the transport closing, or nothing within a duration;
- wait, within a duration, for one of several alternatives, each of which either ends the case with the verdict it earns or lets the case continue;
- capture a value the implementation sent, such as a stream identifier or a setting, and use it in a later step's frame or expectation.

An expectation that is not met ends the case with the verdict of the requirement it checks.

Rust is the syntax. A case is built by constructors and builder methods, and while it is built it may use loops, helper functions and computed values: a family of Autobahn's cases, such as section 9's message sizes or section 7's table of close codes, is one function generating a value per member. The result is data, which the driver interprets: the same interpreter runs every case, whether the target was started by the implementation's own test or given to the runner. A sketch of Autobahn's case 6.4.1, as a server case:

```rust,ignore
/// Autobahn 6.4.1: invalid UTF-8 in the second of three fragments.
pub fn utf8_invalid_in_second_fragment() -> Case {
    Case::server("utf8_invalid_in_second_fragment")
        .reference(rfc6455::section("8.1"), Level::Must, "an endpoint MUST fail the connection on text that is not UTF-8")
        .origin(autobahn("6.4.1"))
        .steps([
            open(),
            send(Frame::text(PART1).fin(false)),
            expect_nothing_for(seconds(1)),
            send(Frame::continuation(PART2).fin(false)),
            within(seconds(1), [on(Close::failed([1007]), end(Verdict::Pass))]).or_continue(),
            send(Frame::continuation(PART3)),
            expect(Close::failed([1007]))
                .earns(Verdict::non_strict("failed at the end of the message, not at the first invalid byte")),
        ])
}
```

Captures are what lets data express the computed values that imported cases learn from the implementation at run time. h2spec's [4.2](https://github.com/summerwind/h2spec/blob/master/http2/4_2_frame_size.go) sends a DATA frame one byte larger than the server's `SETTINGS_MAX_FRAME_SIZE`, and its 6.9.2 first learns the length of the server's response body with a request of its own ([`ServerDataLength`](https://github.com/summerwind/h2spec/blob/master/spec/util.go)). As data, the first is a capture of the setting and a frame whose payload size is that capture plus one. Captures and the expressions over them are deliberately few, those a suite needs, so that every case remains data another program can read.

**The fallback.** A case that must react in ways the model cannot express is written as a function over the session, the interpreter's own step interface, with the same metadata. Such a case states why the model cannot express it. It runs and reports like any other, but it is exported with its metadata only, marked as not expressible, and the suite's case listing counts these cases. Each one is a candidate for extending the model.

The verdicts are:

| Verdict | Meaning | Autobahn | h2spec |
| --- | --- | --- | --- |
| Pass | Every expectation met in the preferred way. | `OK` | passed |
| Non-strict | Conforms to every `MUST`, but a `SHOULD` was not met, or a weaker alternative the RFC allows was taken. | `NON-STRICT` | a strict case failed |
| Informational | No requirement applies; behaviour is recorded. | `INFORMATIONAL` | — |
| Unimplemented | The case needs an optional feature the implementation does not declare; it is not run. | `UNIMPLEMENTED` | skipped |
| Fail | A `MUST` was violated. | `FAILED`, `WRONG CODE`, `UNCLEAN`, `FAILED BY CLIENT` | failed |

**Failure reasons.** Decided by the user on 2026-12-26, [question 15](#open-questions), in the user's words: "Yes, those are all failures, but having logging per test so that the reason why it failed is reasonable. For example, how sus works (nested expectations)." There is one fail verdict, and every failure carries a structured reason, nested as sus's expectations are ([`Assertions#nested`](https://github.com/socketry/sus/blob/708a6b1a729602d27c5735ac8adc29a5a1a44ce1/lib/sus/assertions.rb#L357)): the case, the step that failed, the expectation within it, and any sub-expectation, each with what was expected and what was observed. A sketch of the output:

```text
websocket_server::section_5::fragmented_ping (Autobahn 5.1, RFC 6455 §5.5)
  step 3: expect a close by the peer
    close code: expected one of [1002], observed 1000
  Autobahn's grade: WRONG CODE
```

The reason is the test's failure message under `cargo test` and a nested record in the runner's report; a ported Autobahn case includes Autobahn's own grade name, such as `WRONG CODE`, `UNCLEAN` or `FAILED BY CLIENT`. The session also records a transcript of every byte sent and received, with its time since the case began, and of each frame as the reference model decoded it, kept beside the reason.

**Listing and export.** Because cases are data, a suite can list them without running them, print each with its steps and what it accepts, and export them in a language-independent form, JSON with a versioned schema, generated from the Rust values. In the export, a frame appears both as its fields and as the bytes the reference model encodes for it, unless it depends on a capture; a fallback case appears with its metadata only. The data comes out of the Rust: there is no hand-written case file that Rust is generated from, and the export is never read back as the source of a case.

**The test peer's codec.** Frames, handshakes and field blocks are encoded and decoded by the suite's own reference model, which shares no code with the implementation under test. The decoder of the implementation's output is lenient: it decodes whatever arrives into a structured observation, invalid frames included, so a malformed frame from the implementation is a reported failure rather than a crash of the peer. Cases that depend on exact bytes write them as byte literals. The models favour clarity over speed and are tested against the RFCs' examples and independent third-party implementations. Upstream does the same: Autobahn's peer is autobahn-python's own implementation, and h2spec's is Go's `golang.org/x/net/http2` framer and HPACK coder, each independent of the implementations it tests.

### Rationale

The user decided on 2026-12-26 that cases are values of a shared case model, written in Rust, with a function over the session only as the fallback. A case that is data can be listed, printed with what it expects, compared with Autobahn's and h2spec's cases, and serialised into a form other implementations or a Lean model can read; a case that is a function can only be run. Writing the values in Rust, rather than in a case file, keeps the language's constructors, loops and computed values while a case is built, and keeps the model's types the one definition, checked by the compiler; the language-independent form is generated from those values, rather than JSON being transformed into Rust.

The two features that the first draft took as reasons for imperative cases, computed values and branches, are expressed in the model: branches as alternatives, each ending the case with a verdict or continuing, as Autobahn's `expected` lists and h2spec's verifiers accept alternatives; values learned from the implementation as captures. What remains for the fallback should be rare, and counting it keeps it visible.

The verdict scale is Autobahn's, with its failures as one: `WRONG CODE`, `UNCLEAN` and `FAILED BY CLIENT` are failures, and what distinguishes them is the reason, which names them, as the user decided on 2026-12-26. Tying the worst verdict to the requirement level is h2spec's strict mode made explicit per case: a violated `SHOULD` is non-strict, not a violated `MUST`, and never silently a pass. Under `cargo test` and in the runner, grading is strict, as the user decided on 2026-12-26 ([question 5](#open-questions)): a non-strict verdict fails its test unless the case is listed with a reason.

The peer's codec is independent because a bug shared by the peer and the implementation passes. If the HTTP/2 peer encoded its header blocks with `base-http-hpack`, an HPACK error in `base-http-hpack` would encode and decode consistently, and no case would see it. This is why `base-http-hpack`'s own tests decode with [`fluke-hpack`](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/crates/hpack/tests/hpack_test_case.rs) as an oracle, and why the HTTP/1 tests' raw peer "is independent of the Base codec" ([roadmap M3](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/roadmap.md#m3-native-http1--initial-clientserver-codecs-implemented)).

### Scope

The case model, `Verdict`, the interpreter and `Session` in the core; each suite's frames, observations and captures; each suite's reference model; and the export schema.

### Validation

Beyond upstream, necessary: every case fails against at least one deliberately broken endpoint, and a self-test names the broken endpoint and the case's expected failure message, as `base-scheduler-conformance`'s rejection tests and base-http's sabotaged routes do. Each reference model passes its RFC's examples and agrees with an independent implementation on a shared corpus. Inspect each suite's manifest for a dependency on the implementation it tests. A self-test exports every case and checks the export against its schema, and that it is the same from one run to the next. Inspect each fallback case for its stated reason; the suite's listing reports how many there are.

## Optional features and the ordinary run

Decided by the user on 2026-12-26: there are no opt-in conformance runs, and optional features are declared by the implementation rather than chosen at test time. In the user's words: "I'm slightly against optional conformance tests, not sure that makes sense - I guess if you were like 'Do you support optional feature X then this test should pass' but that can be part of the test run, not an opt-in at test time. Some tests can be marked as optional i.e. does this implementation support feature X should be declared, and then those tests should be expected to pass."

### Requirement

**Every applicable case runs in the ordinary run.** That is the implementation's own `cargo test`, or the runner's normal invocation against a target. No case is `#[ignore]`d, no environment variable or flag enables a case or a group of cases, there is no strict mode or profile, and no task outside the test build runs cases that the ordinary run does not. Filtering by name, as `cargo test` and the runner allow for debugging, is not a conformance run: the runner marks a filtered report as partial, and a partial report is not evidence. Beyond upstream, necessary: otherwise a filtered run looks like a full one.

**Features are declared.** Each suite defines its optional features as a closed set, such as WebSocket's permessage-deflate and subprotocols, HTTP/2's extended CONNECT ([RFC 8441](https://www.rfc-editor.org/rfc/rfc8441.html)), and, over the network, TLS, which the runner configuration gives as h2spec's `--tls` flag and Autobahn's `wss://` URLs do. A feature is optional when the specification lets an implementation support it or not: a negotiated extension, a setting it may decline to advertise, or a transport it may not offer. A case that needs a feature names it in its metadata. The implementation declares the features it supports: in the suite macro's invocation, for its own `cargo test`, or in the runner's configuration, which also states whether the target speaks TLS.

```rust,ignore
mod websocket_server {
    base_conformance_websocket::server_tests! {
        run: super::run_server,
        features: [PermessageDeflate, Subprotocols],
        expect: { /* listed verdicts with reasons, as before */ },
    }
}
```

**One feature per extension or capability, without parameters.** Decided by the user on 2026-12-26, closing [question 13](#open-questions): "let's just settle what it means to support per-message deflate and then run those tests. We don't need fine grained features IMHO." Each suite defines what supporting each of its features means, following upstream: the specification's requirements of an implementation that supports it, and the upstream suite's cases for it, as they are. For permessage-deflate, that definition is settled when its cases are written, in the WebSocket milestone's step 3, from RFC 7692 and Autobahn's sections 12 and 13. An implementation that declares a feature runs all of that feature's cases.

**What Base's implementation supports.** Decided by the user on 2026-12-26, asking: "doesn't supporting the window sizes as described in the RFCs/specs make sense?" base-http-websocket supports every window size RFC 7692 allows, 8 to 15 bits, in both directions, with context takeover and without it ([RFC 7692 §7.1](https://www.rfc-editor.org/rfc/rfc7692.html#section-7.1)). Twelve bits remains Base's default only where the choice is Base's, in what it asks for, and is not a limit on what it accepts. For an 8-bit window, where zlib compresses with a 9-bit window when asked for 8, the behaviour follows what Autobahn's section 13 expects, settled in step 3. Autobahn's section 12 uses the default offer, and section 13 negotiates, in both roles, no context takeover, 9-bit and 15-bit maximum windows, and their combinations ([`case12_x_x.py`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/case12_x_x.py#L213-L342)); a declined offer Autobahn grades `UNIMPLEMENTED` ([L133-L135](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/case12_x_x.py#L133-L135)), and here a declared feature's declined negotiation fails, so Base's runners declaring permessage-deflate expect all of these to pass. base-http's WebSocket design, which planned to decline offers its configuration could not honour, is updated separately.

The consequences:

- **Declared features' cases are expected to pass,** like any other case. If the implementation declines a declared feature in negotiation, such as a server answering a permessage-deflate offer without accepting it, the case fails, saying that the feature was declared but not negotiated.
- **Undeclared features' cases are not run,** and are reported as unimplemented. They never count as passes and need no entry in the expectations list, because the declaration is the record.
- **Cases that check a feature is declined run whenever it is undeclared.** An implementation that does not support a feature must still decline or ignore it correctly: a server without permessage-deflate must answer an offer without the extension ([RFC 7692 §5](https://www.rfc-editor.org/rfc/rfc7692.html#section-5)) and then fail the connection on a frame with RSV1 set, which no negotiated extension defines ([RFC 6455 §5.2](https://www.rfc-editor.org/rfc/rfc6455.html#section-5.2)); a server offering no subprotocols must not select one; an HTTP/2 server without extended CONNECT must not advertise `SETTINGS_ENABLE_CONNECT_PROTOCOL` with the value 1, which would commit it to accepting extended CONNECT requests ([RFC 8441 §3](https://www.rfc-editor.org/rfc/rfc8441.html#section-3)). Such a case names the feature with the condition "when undeclared". Cases that hold whether or not a feature is supported, such as a client failing on a subprotocol it did not offer ([RFC 6455 §4.1](https://www.rfc-editor.org/rfc/rfc6455.html#section-4.1)), name no feature and always run.
- **The expectations list ([question 5](#open-questions)) is for applicable cases only.** It records a non-strict or known failing verdict with its reason. An entry cannot make a case unimplemented: an entry `unimplemented` is refused, and an entry for a case of an undeclared feature fails as a name matching no applicable case. Not supporting a feature is said by not declaring it.
- **A client's exit status is not consulted,** as h2specd does not consult it. For a case of an undeclared feature, the runner does not start the client at all; every case it starts the client for is graded on what the client sent.
- **Autobahn's `UNIMPLEMENTED`** is assigned when permessage-deflate was not negotiated ([`case12_x_x.py`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/case/case12_x_x.py#L133-L135)): Autobahn infers support from the negotiation, here the declaration decides. The comparison treats Autobahn's `UNIMPLEMENTED` as agreeing with an undeclared feature's unimplemented verdict, and as a disagreement for a declared one.
- **`SHOULD` is not optional.** A `SHOULD` requirement applies to every implementation of the protocol, so its cases name no feature and always run; not meeting it is non-strict, which fails unless listed with a reason, never unimplemented, and declaring or not declaring a feature cannot change that. A feature's own cases may check `MUST` and `SHOULD` requirements of that feature, graded as any case is.

### Rationale

The user decided on 2026-12-26 against opt-in conformance tests: what an implementation supports belongs in its declaration, and then those tests are expected to pass, as part of the ordinary run. An opt-in run is a run that does not happen, and its absence is not visible in an ordinary report; a declaration is visible, reviewable, and makes the report say exactly which features were checked. Inferring support from negotiation, as Autobahn does, cannot tell an implementation that never offered a feature from one that broke its negotiation; a declaration can. Running the declining cases for undeclared features keeps an implementation honest about what it does not support, which is where the WebSocket design found the Ruby gems' defects, such as a client accepting a subprotocol it never offered ([WebSocket](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/websocket.md#reference-implementations-and-their-defects)).

The interop runner's exit status 127 lets new cases be added without breaking implementations; with declarations, the same is achieved by features, and h2specd's way of running clients, which this follows, has no such status: a new feature's cases are unimplemented for implementations that have not declared it, while a new case of a declared feature, or of the protocol's core, is expected to pass.

### Scope

Each suite's feature set, the `features` argument of the suite macros, the runner configuration, the interpreter's selection of cases, and the report's unimplemented and partial markers.

### Validation

Self-tests against the suite's reference endpoint and broken variants: a declared feature declined in negotiation fails; an undeclared feature's cases are reported unimplemented and are not run; its declining cases run and fail against a variant that accepts the feature anyway; an expectation entry of `unimplemented`, or for an undeclared feature's case, is refused; a client command is not started for an undeclared feature's case. Search the generated tests for `#[ignore]` and the core and runner for environment variables or flags that select cases. A filtered runner report is marked partial.

## Corpora

Decided by the user on 2026-12-26: upstream corpora are vendored, not dependencies. In the user's words: "upstream corpora doesn't need to be a direct dependency, and ideally it isn't, to avoid having to fetch upstream data. A bake task to update the local cases would be sufficient." The user decided the same day, accepting [question 11](#open-questions), that the update task also writes the committed case list; and, declining question 12 as first drafted, that no corpus is run by an opt-in task, as [optional features and the ordinary run](#optional-features-and-the-ordinary-run) requires, and that there are no Git submodules: "I agree in general with automating it, but I'd like to avoid the need to do git submodules." And, deciding the remainder of question 12 the same day, that the whole hpack-test-case corpus is vendored and always run: "I think vendoring 478 files is not that bad."

### Requirement

Corpora that are data by nature are hpack-test-case, `protocol-hpack`'s RFC 7541 examples and sequence, and later [qifs](https://github.com/qpackers/qifs), the MIT-licensed QPACK offline interop corpus.

- **Vendored.** Each corpus is committed in its suite's `fixtures/` directory, with a record of its upstream repository, revision, licence and what was taken, and its licence file beside it, as `base-http-hpack`'s [fixtures](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/crates/hpack/tests/fixtures/readme.md) are today. Files are copied unchanged, except where the record notes a conversion, such as `protocol-hpack`'s YAML converted to JSON.
- **Not a dependency, and no submodules.** No crate depends on a corpus, and nothing fetches upstream data at build or test time: no download in a build script or test, no crate published from the corpus. No Git submodule is used, in this repository, in a suite's repository, or required of an implementation's.
- **Updated by a Bake task.** `cargo bake conformance:corpus:update NAME --revision REVISION`, a task of `bake-conformance` that each suite's repository adds to its `bake/` package, fetches the corpus at the named revision into `target/`, copies what the record says to take into `fixtures/`, rewrites the record, and writes the committed case list. Updating is a reviewed change to committed files. Renamed from `corpus:update` to `conformance:corpus:update` on 2026-12-27 by the user, because Bake's convention is one namespace per package and a bare `corpus:` would be ambiguous with fuzz corpora.
- **The case list.** Decided by the user on 2026-12-26: `conformance:corpus:update` writes the committed case list, a generated Rust file of macro invocations, one per vendored file, which says it is generated and by which task; a self-test checks that the list and the directory agree. Each vendored story or example is one named `#[test]`, such as `hpack_test_case::nghttp2_story_00`: the section is the corpus's declared name with hyphens as underscores, `hpack_test_case` for `hpack-test-case`, and the case is the file's path in the corpus without its extension, its directories and stem joined by `_`, `nghttp2_story_00` for `nghttp2/story_00.json`. Changed from the nested `hpack_test_case::nghttp2::story_00` on 2026-12-27 by the user, because a case's identifier is one flat Rust identifier, unique in the suite, by which expectations, `--case` and reports name it.
- **Compiled in.** A suite includes its vendored files with `include_str!`, so the data travels inside the suite crate and an implementation's tests never read a path in another crate.
- **All of it runs.** Every vendored file is a case of the ordinary run. What is vendored is what the suite checks; there is no larger run elsewhere.

**Corpus stories as cases.** A story is read from its vendored JSON when its test runs and becomes a value of the case model, as any case is. Corpora therefore appear in listings and exports like other cases, with their origin, such as hpack-test-case `nghttp2/story_00`. A raw story, a header list with no encoding, is a case for an encoder: the implementation encodes it with each encoder configuration its runner supplies, and the suite's reference decoder checks the fields and the table after each block.

**All of hpack-test-case is vendored**, in the HPACK suite, `base-http-hpack-conformance`, in base-http's repository, which takes over the subset `base-http-hpack`'s tests vendor today. Decided by the user on 2026-12-26, closing [question 12](#open-questions): every one of the corpus's 478 files at the recorded revision, the 446 encoded stories in 14 directories and the 32 raw stories, is vendored unchanged as plain files and is a case of every ordinary run, used as upstream's README says: a decoder decodes each story's cases in order in one compression context, and an encoder encodes the raw stories and has the result decoded by another decoder, here the suite's reference decoder ([README](https://github.com/http2jp/hpack-test-case/tree/8a1406e7d14bfcb6c046021f13cc15cfb162726d#json-format)). There is no selection, and no story is left to a separate run. The measurements below record what that costs.

**Hand-written cases for the static table.** No story uses 18 of the static table's 52 distinct names, as the measurements found, so the corpus, whole as it is, never checks their entries. Beyond upstream, kept by the user's decision: hpack-test-case is silent on them, and RFC 7541's Appendix A defines them. The HPACK suite has hand-written cases that encode and decode each of them, by name alone and, where the table has one, by name and value.

### Measurements of hpack-test-case

Measured on 2026-12-26, before the decision, on aiko (AMD Ryzen 9 9950X3D, 32 threads, rustc 1.100.1), on a copy fetched into a scratch directory at `8a1406e7d14bfcb6c046021f13cc15cfb162726d`, the revision `base-http-hpack` imports, with `base-http-hpack` at base-http `ceba6e31`. Times are for one thread, without parallel tests.

| | Whole corpus, as vendored | A selection, for comparison only | Today's subset in `base-http-hpack` |
| --- | --- | --- | --- |
| Files | 478 (446 encoded stories in 14 directories, 32 raw) | 94 | 60, with `protocol-hpack`'s 6 beside them |
| Size on disk | 66 MB (67,855,883 bytes) | 9.9 MB | 0.4 MB, with `protocol-hpack`'s files |
| Git, as one commit packed by `git gc` | 2.55 MiB | 422 KiB | — |
| Loose Git objects before packing | 11.2 MiB | — | — |
| Published crate, as `cargo package` measures it | 6.1 MiB compressed, 64.8 MiB unpacked | about 1.1 MB as a gzip archive | — |
| Compiled in with `include_str!`: clean debug build of a crate holding only the data | 0.5 to 0.9 s; a 69 MB test binary | — | — |
| Decoding every encoded story, with JSON parsing, debug test build | 1.67 s | 0.23 s | — |
| The same, release build | 0.22 s | 0.03 s | — |
| Decoding alone, without JSON parsing, debug and release | 0.31 s and 0.05 s | — | — |
| Encoding every raw story, per encoder configuration, checked by `base-http-hpack`'s decoder and `fluke-hpack`, debug | 4.1 s | 1.3 s | — |
| The same, release | 0.37 s | 0.12 s | — |
| The longest single story, debug: raw `story_30`, all 18 configurations `base-http-hpack` tests | 16 s | — | — |

These costs now fall on base-http's repository and its `cargo test`, where the suite lives, and on its published suite crate. The corpus compresses well in Git because its fourteen encoded directories are the same 32 stories encoded fourteen ways. For comparison, the whole corpus as a `tar` compressed with gzip is 6.3 to 6.6 MB, with zstd at level 19 1.9 MB, and with xz 1.6 MB. crates.io accepts crates of up to 10 MB compressed and 512 MB unpacked by default ([`publish_limits.rs`](https://github.com/rust-lang/crates.io/blob/main/src/config/publish_limits.rs#L34-L35)).

### Test time

The whole corpus costs test time, and most of it in debug builds, which is what `cargo test` builds. Measured on one thread, as above: decoding every encoded story takes 1.67 s in a debug build, about 1.3 s of it reading and parsing JSON rather than decoding; encoding every raw story takes 4.1 s per encoder configuration the implementation supplies, so an implementation testing the 18 configurations `base-http-hpack` tests today spends about 74 s of one thread encoding in a debug build, and 6.7 s in a release build. The longest story, raw `story_30`, takes 16 s over those 18 configurations. These costs are accepted with the decision; none of them is a reason to make a case opt-in.

Suggestions for keeping it reasonable, not decided, each of which keeps every case in the ordinary run:

- **One test per story and configuration.** If the suite macro expands one named test for each raw story under each encoder configuration the implementation supplies, rather than one per story, libtest runs them in parallel, and the longest is `story_30` under one configuration, under a second in a debug build on average. The total work is the same; the wall time is shared across the machine's threads.
- **Optimise the suite, not the implementation.** A dependent can build the suite crate and its JSON parser optimised in its test profile while its own crates stay unoptimised, with debug assertions and overflow checks, in its workspace's root manifest, where Cargo reads profiles, as base-http's own root manifest would for `base-http-hpack`'s tests:

  ```toml
  [profile.test.package.base-http-hpack-conformance]
  opt-level = 3

  [profile.test.package.serde_json]
  opt-level = 3
  ```

  Checked on 2026-12-26 with a scratch workspace: under `cargo test`, Cargo compiles the overridden dependency with `-C opt-level=3` and the workspace's own crate and test without it. How much of the debug-build time this saves is not measured; the JSON parsing, the suite's reference decoder that checks encoded blocks, and the driver are on the suite's side, while the implementation's own encoder and decoder stay unoptimised. `[profile.test.package."*"]` does the same for every dependency outside the workspace.
- **Parse once per test.** Each test parses only its own story, with `include_str!` supplying the text, so no test pays for the corpus as a whole.

### Background: a selection, not adopted

Before the decision, a selection was measured as an alternative to vendoring the whole corpus. It is recorded here as background, because it shows what the corpus exercises; it is not part of the design.

**Which stories exercise what.** A classifier written for this measurement walked every block of every encoded story and recorded the HPACK behaviours it exercises: each representation and whether its name is static, dynamic or literal; Huffman and raw strings; empty values; integers longer than their prefix; references to the dynamic table; eviction on insertion and on a size update; size updates up, down and to the same size; and changed table size settings, 26 behaviours in all. Stories 00 to 19 are small, at most ten blocks; stories 20 to 31 are longer, 33 to 646 blocks.

- **Today's subset misses behaviours.** Stories 00, 01, 03 and 15 of each directory never evict an entry, on insertion or on a size update, never take a literal's name from the dynamic table, never carry an empty value, and never encode a value length longer than its prefix, in any directory.
- **Six stories per directory cover them all.** Adding stories 23 and 26 to 00, 01, 03 and 15 covers every behaviour any story of that directory exercises, in every directory; story 26 is needed only for the Huffman directories' raw strings. The smallest covering choice is still 5.5 MB, because empty values and long value lengths occur only in the long stories.
- **Region coverage of `base-http-hpack` agrees.** Decoding the 446 encoded stories, and decoding the six per directory, leave exactly the same regions of `base-http-hpack` uncovered, 556 of 932 by that test alone; today's four leave 23 more, 20 of them in the dynamic table's eviction. For encoding, the raw stories 00, 01, 03, 15, 16, 20, 23, 26, 28 and 29 leave the same regions uncovered as all 32 except two, both in the static table's name lookup: the fallbacks for a header name of a given length that matches no static name, reached only because some raw story happens to carry such a name.
- **No story reaches some of the static table.** The raw stories use 34 of the static table's 52 distinct names, and none of `authorization`, `host`, `range`, `www-authenticate` or 14 others, which is why the suite has hand-written cases for them.

The selection, those six stories of every encoded directory and those ten raw stories, was 94 files and 9.9 MB, about 1.1 MB as a published crate. Its coverage was measured against behaviours on the wire, which hold for any implementation, and against one implementation's regions, which do not: another implementation's decoder, a table-driven Huffman decoder for instance, may have paths that only the stories left out reach. Vendoring the corpus as one compressed archive, 1.6 to 1.9 MB, was also considered, and set aside because Git already packs the plain files into 2.55 MiB and an archive's updates cannot be reviewed from the diff.

### Rationale

The user decided on 2026-12-26 that corpora are vendored and updated by a Bake task, to avoid fetching upstream data, with no Git submodules; that the update task writes the committed case list; and that no conformance run is opt-in. Compiling the files in follows from vendoring: a suite is a development dependency of implementations in other repositories, so the data must travel with the crate rather than be found at a path. Generating the list in the update task puts all handling of upstream data in one place, the task, keeps builds free of a build script, and changes the list in the same reviewed commit as the files. Since nothing is opt-in, the question of a "whole corpus run" became the question of what the suite contains, and the user decided it contains the whole of hpack-test-case, because that is what upstream has: "just doing what upstream has makes sense to me." Choosing a selection would be an opinion of Base's, which [following upstream](#following-upstream) avoids; the coverage measurements are background, not the reason. The costs are recorded, small in Git, 2.55 MiB, moderate in test time, as [test time](#test-time) states, and the published crate's 6.1 MiB is within crates.io's limits.

This differs in principle from `base-scheduler-conformance`'s macros, whose case lists are written by hand in the macro: here a corpus's list is generated from the files, but by the update task and committed, so the test build reads only committed sources.

### Scope

Each suite's `fixtures/` directory, its record and generated case list, in the suite's repository; the `conformance:corpus:update` task in `bake-conformance`; and the macro in `base-conformance` that the generated case list invokes.

### Validation

Inspect each corpus's record for its source, revision, licence and what was taken. The self-test checks the generated list against the directory. Run `conformance:corpus:update` at the recorded revision and check that it changes nothing. Search the crates, build files and repository for network access at build or test time, `.gitmodules`, and dependencies on a corpus. Search the generated tests for `#[ignore]`. Check that the vendored hpack-test-case directory holds all 478 files of the recorded revision, and that the generated list names each of them; check that the HPACK suite's hand-written cases cover the 18 static-table names no story uses.

## Reporting and integration

### Requirement

An implementation runs a suite by invoking its macro in a module with a runner and its expectations:

```rust,ignore
mod websocket_server {
    base_conformance_websocket::server_tests! {
        run: super::run_server,
        features: [PermessageDeflate],
        // Hypothetical entries, each with its reason.
        expect: {
            ping_answered_after_fragmented_message: non_strict("answers only the latest ping, as RFC 6455 §5.5.3 permits"),
            close_after_invalid_utf8_in_reason: failing("the close reason is checked only after the close code"),
        },
    }
}
```

- Each case expands to a named `#[test]`, which builds the case's value, creates a fresh endpoint through the runner, and has the interpreter run it, so `cargo test` lists, filters, parallelises and reports cases without a custom harness, and one failing case does not stop the others. Tests are grouped in modules by section, such as `websocket_server::section_5_5::fragmented_ping`.
- A test passes when its verdict is a pass or informational, or equals the verdict its expectation lists. Any other verdict fails the test with the case's reason and transcript; a non-strict verdict that is not listed fails, which is h2spec's strict behaviour, decided by the user on 2026-12-26 ([question 5](#open-questions)). Grading starts strict; any deviation from it, for a case or a suite, needs a stated good reason recorded where it is made.
- A listed expectation must carry a reason. Informational verdicts need no entry, since they are recorded in the report either way. A case that is listed but now passes fails, saying the entry should be removed, so the list stays true. A listed name that matches no case fails a generated check.
- Cases of an undeclared feature are not run and are reported unimplemented, never as passes, without an entry; cases of a declared feature are expected to pass. An entry cannot mark a case unimplemented, as [optional features](#optional-features-and-the-ordinary-run) requires.
- The runner is a library in `base-conformance`, behind its `runner` feature, and each wire suite builds its own binary from it, such as `base-http-websocket-conformance`, as Autobahn and h2spec are each one tool for their protocol. A suite's binary runs that suite over the network and writes a JSON Lines report, one record per case: suite, case, origin, reference with section and level, role, feature, verdict, expected verdict, the nested reason, duration, and the transcript's path when kept. Its first record states the target, the declared features, and whether the run was filtered, in which case the report is partial and not evidence. It prints a summary by verdict and exits non-zero when any verdict is not expected. It can write JUnit XML, as h2spec does, for CI systems that display it.
- The runner's `list` command prints a suite's cases with their references, steps and accepted alternatives, without running them, and its `export` command writes them in the language-independent form described in [writing cases](#writing-cases).
- A comparison mode reads Autobahn's or h2spec's report beside the runner's report, maps case identifiers by origin, and lists every disagreement. The comparison is generic, in the runner library; reading Autobahn's and h2spec's reports belongs to the WebSocket and HTTP/2 suites. It compares verdicts, and for Autobahn also what each case accepts: Autobahn's per-case reports record the case's `expected` records and `expectedClose`, its acceptable close codes ([`fuzzing.py`](https://github.com/crossbario/autobahn-testsuite/blob/9afe7cf359/autobahntestsuite/autobahntestsuite/fuzzing.py#L124-L140)), which the comparison checks against the ported case's alternatives. h2spec reports its expectations only for failed cases, so its comparison is by verdict.

### Rationale

Named tests are what `base-scheduler-conformance` chose, and the reasons carry over: ordinary tooling, isolation of failures, and new cases reaching every implementation by a dependency update. Expectations with reasons are what the WebSocket design already requires of Autobahn: "every case is OK, or NON-STRICT or INFORMATIONAL with a recorded reason" ([WebSocket](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/websocket.md#conformance-interoperability-and-performance-evidence)). Failing a stale entry keeps the evidence visible, as missing evidence must remain visible as unverified in [base-design](https://github.com/base-rs/base-design/blob/main/design/project-requirements.md). JSON Lines matches base-http's benchmark records.

### Scope

The suite macro machinery, the expectation lookup and the runner library in `base-conformance`; each suite's macros and binary.

### Validation

Self-tests: a listed case that passes fails; an unknown listed name fails; an unlisted non-strict verdict fails; an undeclared feature's case reports unimplemented without running, and a declared feature declined in negotiation fails. The runner's report is checked against a schema in its tests. The comparison is run on a recorded Autobahn report in which a ported case's accepted close codes were changed, and must report the difference.

## Where things live

Decided by the user on 2026-12-26, closing [question 1](#open-questions). In the user's words: "base-conformance should not actually include any conformance test suites, it should just have shared tasks (bake or otherwise) and supporting scaffolding. I think the actual conformance test suites should live in the relevant crates or their own repos."

### Requirement

**`base-conformance` holds only shared tasks and scaffolding.** Its workspace:

| Package | Directory | Responsibility | Normal dependencies |
| --- | --- | --- | --- |
| `base-conformance` | `.` | The protocol-independent case model: steps, expectations, alternatives, captures and metadata, which each suite extends with its frames and observations. The interpreter and `Session`; verdicts and nested failure reasons; transcripts; expectation lookup, feature declarations and the selection of applicable cases; the macro machinery that expands a suite's case list, hand-written or generated from a corpus, into named tests; the test peer's wire driver behind a `network` feature, with TLS behind `tls`; the export behind `export`; and the runner library behind `runner`: target configuration, the JSON Lines and JUnit reports, `list`, `export`, and the comparison by origin. | None by default. With `export`: `serde`. With `tls`: `rustls`. With `runner`: `serde_json`. |
| `bake-conformance` | `crates/bake` | Shared Bake tasks, a thin Bake integration as `bake-benchmark` is for Base's benchmark tooling ([`Cargo.toml`](https://github.com/base-rs/bake-benchmark/blob/5cdfcbbbdf0ad3ae803a4b94d16fdc61088892de/Cargo.toml)): `conformance:corpus:update`, as [corpora](#corpora) describes, and `conformance:check`, the independence check below. | `bake`, and what fetching a corpus at a revision needs. |

No suite, protocol case, frame vocabulary, reference model or vendored corpus is in this repository. Its self-tests use a small protocol defined in its tests, a line-based echo, so that the interpreter, reasons, expansion, driver, report and export are each exercised without a real protocol.

**Each suite lives with its protocol,** as a crate of its own in the workspace of Base's implementation of that protocol, as `base-scheduler-conformance` is in base-scheduler's. Everything specific to the protocol is in the suite: its frame vocabulary and observations, its reference model, its cases and ported cases with their notices, its vendored corpora with their records and generated case lists, its application definition, such as the HTTP conform application, its readers of Autobahn's or h2spec's reports, its runner binary, and its self-tests.

| Suite | Package | Repository and directory | Tests | Normal dependencies |
| --- | --- | --- | --- | --- |
| WebSocket | `base-http-websocket-conformance` | base-http, `crates/websocket-conformance` | `base-http-websocket`, through base-http's server and client | `base-conformance` with `network`. With `deflate`: `flate2`. |
| HPACK | `base-http-hpack-conformance` | base-http, `crates/hpack-conformance` | `base-http-hpack` | `base-conformance`, `serde_json` to read the vendored stories. |
| HTTP/1 | `base-http1-conformance` | base-http, `crates/http1-conformance` | `base-http1`, through base-http's server and client | `base-conformance` with `network`. |
| HTTP/2 | `base-http2-conformance` | base-http, `crates/http2-conformance` | `base-http2`, likewise | `base-conformance` with `network`; `base-http-hpack-conformance` for its reference model. |
| QPACK and HTTP/3 | `base-http-qpack-conformance`, `base-http3-conformance` | base-http, when M9 starts | `base-http-qpack`, `base-http3` | Decided when designed. An HTTP/3 suite at the wire needs a QUIC peer independent of `base-quic`. |
| QUIC | `base-quic-conformance` | base-quic, `crates/conformance`, when M8 starts | `base-quic` | Decided when designed. |

Names follow `base-scheduler-conformance`: the implementation's package name with `-conformance`. A suite could move to a repository of its own later, if outside users or its size call for it; implementations would only change where the dependency comes from.

**Independence in a shared workspace.** Sharing a workspace does not relax independence, as base-http's [HTTP/3 packages](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/http3.md#packages-and-dependencies) say of `base-quic-wire`:

- A suite has no normal or development dependency, direct or through another crate, on the implementation it tests or on any Base protocol implementation, nor on `base-scheduler`, a concrete scheduler, Tokio, `http`, `http-body` or Hyper. In base-http, that excludes `base-http`, `base-http1`, `base-http2`, `base-http-hpack`, `base-http-websocket`, `base-http-protocol`, `base-http-server`, `base-http-client` and `base-http-fixtures`. A suite depends on `base-conformance`, on another suite only for its reference model, and on protocol-independent libraries.
- The implementation depends on its suite only as a development dependency, by path and version, as `base-scheduler-tokio` depends on `base-scheduler-conformance`.
- The reference model is the suite's own code. It shares no module with the implementation, by `#[path]`, `include!`, a symbolic link or a common internal crate, and a fix to one is not copied into the other.
- Independent third-party implementations, such as tungstenite or `fluke-hpack`, are development dependencies of the suite only, as oracles that check its reference model.
- Adapters belong to the implementation: its runner functions, and the adapter that hosts the HTTP conform application on its server's application interface, live in the implementation's own tests or a test-support crate of its, never in the suite.
- `cargo bake conformance:check`, from `bake-conformance`, enforces the dependency rules. Each suite names, in `[package.metadata.conformance]`, the packages it must not reach; the task resolves the suite's graph with `cargo metadata`, normal and development dependencies with all features, and fails on any of them; and it fails if an implementation depends on its suite other than as a development dependency. Each repository runs it in CI. Beyond upstream, necessary: with suite and implementation in one workspace, an accidental dependency is one line of a manifest away.
- The crates forbid `unsafe` code.

**Publishing.** Each crate is published to crates.io once it is usable, as the user decided ([question 10](#open-questions)): `base-conformance` and `bake-conformance` from this repository, and each suite from the repository it lives in, with that repository's release tooling, as `base-scheduler-conformance` is released from base-scheduler. A suite's licence is MIT, as its repository's is, except the WebSocket suite, `MIT AND Apache-2.0`, for its ported Autobahn cases, as [importing](#importing-autobahn-and-h2spec) requires; base-http's licence checks must accept that one crate's expression.

**Relation to `base-scheduler-conformance`.** It stays in base-scheduler and is the precedent for where suites live. It tests implementations of a Rust trait, with async closures over fixtures; these suites test protocols, with case values interpreted by a peer. They share principles, not code, as [question 7](#open-questions) settles.

**Relation to base-http's behaviour suites.** `protocol_tests!` in `base-http-fixtures` checks the Base client against the Base server through the application interface, in both placements. Conformance suites check one endpoint against an independent peer. Both stay, now in the same repository.

### Rationale

The user decided on 2026-12-26 that `base-conformance` holds only shared tasks and scaffolding, and that the suites live in the relevant crates or their own repositories. Placing each suite in the workspace of its protocol's implementation follows `base-scheduler-conformance`, which lives in base-scheduler and which backends take as a development dependency. A suite beside its implementation is versioned with it, a case and the fix it reveals can land in one change, and the suite's CI, including the cross-checks against Autobahn and h2spec, is the protocol's own. Implementations outside Base depend on the published suite crate either way.

What is shared is what is independent of any protocol, and one copy keeps it the same across suites: every suite's cases, reasons, reports and exports read alike, the Lean path reads one export schema, and a fix to the interpreter reaches every suite by a dependency update. The runner is a library rather than one binary, because a single binary in this repository would have to depend on suites in other repositories, reversing the direction in which suites depend on `base-conformance`; a binary per suite follows upstream, where Autobahn and h2spec are each a tool for one protocol. Shared Bake tasks come as a task crate, as `bake-benchmark` brings the benchmark tooling's tasks to each repository's `bake/` package.

The first draft's single workspace kept suites independent by a repository boundary; that boundary is now a set of rules and a task that checks them. The HTTP/2 suite still uses the HPACK suite's model, now within base-http's workspace. The hpack-test-case corpus and its test time move to base-http with its suite, as [corpora](#corpora) records. Whether a suite lives in its protocol's repository or one of its own, the user allowed either; the precedent decides for the protocol's repository, and no question remains.

### Scope

The workspace of `base-conformance`; each suite crate's manifest and metadata in the repository it lives in; and each implementation's development dependency on its suite.

### Validation

Inspect `base-conformance`'s workspace for any protocol-specific code or vendored data. Run `cargo bake conformance:check` in each suite's repository, in CI, and check it against a scratch suite given a forbidden dependency, which must fail. Inspect `cargo tree -e normal,dev` for each suite, with default and all features. Search every crate for `unsafe`.

## Importing Autobahn and h2spec

### Requirement

- Autobahn's cases are ported case by case to the WebSocket suite, sections 1 to 7, 9 and 10 for the core and 12 and 13 for permessage-deflate. Each ported case, in `base-http-websocket-conformance`, keeps Autobahn's identifier as its origin, its description and expectation as documentation, and its acceptable alternatives and verdicts, unless a disagreement is recorded. Case 9 is graded as Autobahn grades it, on the echoed messages, and its durations are recorded, as Autobahn's reports show them, without grading them.
- h2spec's cases are ported to the HTTP/2 suite, `base-http2-conformance`, server cases from `generic/`, `http2/` and `hpack/`, client cases from `client/`, with h2spec's identifier as origin, RFC 9113's section as reference, and h2spec's strict cases at `SHOULD`. Where RFC 9113 changed a requirement, the case follows RFC 9113 and records the change.
- Ported files keep their upstream copyright and licence notice. Autobahn is Apache-2.0: the WebSocket suite's ported files carry an Apache-2.0 notice and a statement of changes, the crate includes the Apache-2.0 licence text, and its manifest declares `MIT AND Apache-2.0`, as [question 6](#open-questions) asks. h2spec is MIT, as Base is, and its copyright, "Copyright (c) 2014 Moto Ishizawa", is kept in the ported files, as `base-http-hpack` keeps the copyright of the code it ports from `protocol-hpack`.
- The originals run alongside the ports, against the same implementations over the network: Autobahn's frozen image and h2spec's 2.6.0 release in the CI of the repository where each suite lives, base-http's for both, against Base's server and client and at least one independent implementation per protocol. The runner's comparison lists each disagreement, and each is resolved by fixing the port, recording that the original is wrong or lenient with the RFC's text, or recording that the port deliberately differs. A port is complete when no disagreement remains unexplained. After that, the original remains a cross-check, run for each release.
- Cases beyond the originals are written from the RFCs where the originals are silent, following upstream as [following upstream](#following-upstream) describes: for WebSocket, RFC 6455 §4's opening handshake requirements (version, method, key validation, a subprotocol not offered) and the close codes in the IANA registry; for HTTP/2, RFC 9113's field validation and other changes, and RFC 8441. There are no cases for behaviour no specification requires. Decided by the user on 2026-12-26, [question 15](#open-questions): Origin policy, which RFC 6455 §10.2 leaves to the server, is tested in base-http-websocket's own tests, in the user's words: "Okay, if this is not something that's specified by RFCs/specs, then I see no need for that to be in a conformance test, but it would make sense to test it in the crates own integration / unit tests."; and HTTP/2's [abuse limits](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/http2.md#abuse-limits), whose numbers RFC 9113 §10.5 does not give, are tested by base-http's own tests: "Seems reasonable, these are not conformance tests."

### Rationale

Porting, rather than reimplementing from the RFCs alone, inherits a decade of other implementations' experience of what goes wrong. Running the originals alongside is what makes a port evidence rather than a claim, and the user asked for it until verdicts agree. Autobahn is frozen on Python 2.7 and h2spec has not been released since 2020, so the cross-check may stop being runnable; the ports must stand without them by then. The WebSocket design's defects table lists the handshake defects Autobahn does not test ([WebSocket](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/websocket.md#reference-implementations-and-their-defects)).

### Scope

The ported modules of the WebSocket and HTTP/2 suites in base-http, their notices, and base-http's CI cross-check workflows.

### Validation

Inspect the ported files for notices and origins, the manifests for licences, and the recorded comparison for every ported case.

## Roadmap placement

1. **Scaffolding and WebSocket suite, in the WebSocket milestone's step 2.** In this repository, `base-conformance` with the case model and its interpreter, the network driver over plain TCP, reasons, listing, export and the runner library, and `bake-conformance` with `conformance:check`. In base-http, `base-http-websocket-conformance` with its server and client cases, Autobahn sections 1 to 7, 9 and 10, and the handshake cases. [Step 2](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/websocket.md#roadmap-placement)'s exit evidence stays as base-http decided it, Autobahn; the suite adds to it when it passes against Base's real server and client over loopback, in base-http's `cargo test`, and its ports agree with Autobahn's `fuzzingclient` and `fuzzingserver` against the same implementations ([question 9](#open-questions)).
2. **permessage-deflate, in step 3.** Autobahn sections 12 and 13 and RFC 7692's negotiation cases. Until step 3, Base's runners do not declare permessage-deflate, so its cases are reported unimplemented and its declining cases run; from step 3, since the feature is on by default, they declare it and all its cases must pass, which they can, since base-http-websocket supports every window size RFC 7692 allows, as the user decided on 2026-12-26 ([optional features](#optional-features-and-the-ordinary-run)).
3. **HPACK, HTTP/1 and HTTP/2, in M7, in base-http.** `bake-conformance` gains `conformance:corpus:update`. The HPACK suite, at the codec layer, takes over `base-http-hpack`'s vendored corpora, moving them from `crates/hpack/tests/fixtures` into the suite, which then run through the suite, updated by `conformance:corpus:update`; the ignored whole-corpus test and its hand-made checkout are retired, as [corpora](#corpora) requires. The HTTP/1 suite, which has no upstream suite, covers RFC 9112's framing from its text, including its message-length rules and the request smuggling it warns of (§6.3, §11.2), which base-http's codec also tests today, and the [protocol switching](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/protocol-switching.md#validation) wire forms. The HTTP/2 suite ports h2spec, adds TLS with ALPN to the network driver, and is M7's conformance evidence with h2spec as the cross-check, in place of h2spec alone in [HTTP/2's interoperability evidence](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/design/http2.md#interoperability-evidence).
4. **QPACK, QUIC and HTTP/3, in M8 and M9.** The QUIC suite in base-quic's workspace, QPACK and HTTP/3 in base-http's. Designed when they start: QPACK from qifs and RFC 9204's rules, QUIC limited to lossless cases such as Initial datagram size, transport parameter and frame encoding errors, and stream state, and HTTP/3 from RFC 9114's stream and settings rules.

On acceptance, base-http's WebSocket and HTTP/2 notes and roadmap would gain the suite crates and could cite them beside their existing exit evidence; this proposal does not change base-http.

## The Lean path

This is a later, separate track; this design does not commit to it, but leaves room for it.

Cedar's verification-guided development is the precedent ([Disselkoen et al., "How We Built Cedar: A Verification-Guided Approach", arXiv:2407.01688](https://arxiv.org/abs/2407.01688)): an executable model of the system is written and properties of it are proved mechanically; the production code is written separately and checked against the model by differential random testing; and properties of parts the model does not cover are checked by property-based testing. The paper reports 4 bugs in Cedar's policy validator found while carrying out proofs, and 21 more found by differential and property-based testing. The model, proofs and testing harness live in a separate repository, [cedar-spec](https://github.com/cedar-policy/cedar-spec), with the Lean formalisation in `cedar-lean`, the harness in `cedar-drt` and a foreign-function bridge in `cedar-lean-ffi`, beside the Rust production code in `cedar`.

For Base, the corresponding pieces would be: a Lean model of a protocol's rules, for example a WebSocket frame decoder as a function from bytes to frames or a close code, or an HPACK decoder over a table; proofs about it, such as that decoding an encoding returns the fields, or that every accepted frame obeys RFC 6455's §5 rules; and differential testing of Rust implementations against it. This design leaves room for that in five ways, one of them now limited to HPACK:

- **Requirement identifiers.** Every case names its RFC section and requirement. A Lean theorem can name the same requirement, giving a table from requirement to cases to theorems, and showing which requirements are tested, which proved, and which neither.
- **Cases as data.** Since cases are values, exported in a language-independent form, a Lean model can be checked against what each case accepts, not only against what an implementation did. For each exported case, the model is run on the peer's steps and yields the behaviours the specification allows, with captures resolved from the model's own output; these are compared with the case's alternatives and their verdicts. A behaviour the model allows that the case grades as a failure shows a case that is too strict; a behaviour the case passes that the model forbids shows a case that is too lenient. This checks the suites themselves, which no run against an implementation can, and needs no foreign-function bridge, since the model reads the export; Lean's own library includes a JSON parser, `Lean.Json` ([`Lean/Data/Json.lean`](https://github.com/leanprover/lean4/blob/master/src/Lean/Data/Json.lean)). Fallback cases are exported with their metadata only, so they are excluded from this check and counted.
- **Reference models.** The suites' reference models are pure functions of bytes, without I/O, the same shape an executable Lean model has. Differential testing can compare the Lean model with the Rust model first, then with implementations, and a model found wrong is corrected in one place.
- **Transcripts.** Every run records what was sent and received, in order, with its time since the case began. A Lean model can judge a transcript, answering whether the observed behaviour is one the specification allows, which also covers behaviour that no case's alternatives anticipated.
- **The codec interface, for HPACK only.** A differential harness needs to drive an implementation deterministically, without I/O, as Cedar's harness calls production code and the model on the same generated input. The HPACK suite's codec traits are that interface, so a future harness, with generators in the style of `arbitrary` as `cedar-drt` uses, drives any implementation's HPACK codec without a new adapter. The wire suites have no such interface, since they test the real client or server over a socket: a differential harness for WebSocket or HTTP/2 would drive each implementation's own sans-IO core through an adapter written for it, or judge transcripts of real runs. This is what testing at the wire costs the Lean path.

Nothing in this repository or the suites depends on Lean. If the track starts, it would be a repository of its own, as cedar-spec is, depending on the suites' exported cases, models and transcripts and not the other way round; since the export schema is `base-conformance`'s, one reader serves every suite, wherever it lives; HPACK and WebSocket framing are small and pure enough to start with.

## Validation of this proposal

The project is evidence only if its suites can fail and its peer is right. Beyond each section's validation:

- **Upstream.** Every case names its upstream, and every addition of Base's own is in [the list of additions](#additions-beyond-upstream) with its reason.
- **Self-tests.** Each suite runs every case against its own reference endpoint, which must pass, and against broken variants, each of which must fail named cases with their expected messages. This shows the cases can fail; it is not evidence that an implementation conforms, since the reference endpoint shares the peer's model.
- **Model checks.** Each reference model passes its RFC's examples and agrees with an independent implementation, tungstenite for WebSocket and `fluke-hpack` for HPACK, on the suite's corpus and on generated input.
- **Cross-checks.** The comparison with Autobahn and h2spec, recorded per ported case, of verdicts and, for Autobahn, of what each case accepts.
- **Export.** Every case is exported and checked against the schema, and the count of fallback cases, which the export cannot carry, is reported per suite.
- **Independent targets.** The runner's report against at least one implementation other than Base's per protocol, such as Python's `websockets` and nghttp2, recorded with each release, so that a case all implementations fail is examined as a possible error in the case.

## Open questions

Re-examined on 2026-12-26 under [following upstream](#following-upstream). Each question is marked as decided by the user, proposed as settled by following upstream or a decision already made, or still needing the user's judgement. None still needs the user: questions 6, 7, 8, 9 and 14 are settled by following upstream or decisions already made, question 4 is withdrawn, and the rest are decided.

1. **Repository and names.** Decided by the user on 2026-12-26, in place of the first draft's recommendation of one repository holding the core and every suite. In the user's words: "base-conformance should not actually include any conformance test suites, it should just have shared tasks (bake or otherwise) and supporting scaffolding. I think the actual conformance test suites should live in the relevant crates or their own repos." `base-conformance` holds only shared tasks and scaffolding; each suite is a crate of its own in its protocol's repository, following `base-scheduler-conformance`, named after the implementation with `-conformance`, and could move to a repository of its own later. The user allowed either place, and the precedent decides; no question remains. See [where things live](#where-things-live).
2. **The layer each suite tests.** Decided by the user on 2026-12-26, in place of the first draft's recommendation of both an in-process sans-IO form and a network form from the start, with every case running in both. In the user's words: "conformance testing should operate at the layer that's likely to catch incompatibilities that would be experienced by a public facing user. The level of the test, in other words, will depend on the nature of what kind of conformance is expected. For HPACK, this is probably different (lower level) than WebSockets." The term "public facing user" was the user's and provisional: "public facing user might be the wrong term, but that makes sense to me." This design therefore states the rule as the layer where an incompatibility would be observed in practice. Each suite tests at that layer and says which and why: HPACK at the codec, as hpack-test-case defines it; WebSocket, HTTP/1 and HTTP/2 at the wire, through the real client or server over a socket, as Autobahn and h2spec do; QPACK, QUIC and HTTP/3 by the same rule when designed. The sans-IO interface with a virtual clock is no longer a requirement, and the wire suites do not offer it; what that loses is stated in [the interface under test](#the-interface-under-test). No further question arises: offering an in-process wire form as a convenience would be an addition the principle excludes.
3. **Case files.** Decided by the user on 2026-12-26, in place of the first draft's recommendation of Rust functions for scripted cases and upstream data for corpora read into tests by a build script. Cases are values of a shared case model, written in Rust: the model is defined once as Rust types, each case is a value built from them, with constructors, loops and computed values while it is built, and the result is data the driver interprets; a case written as a function over the session is the fallback only, for a case that must react in ways the model cannot express. Cases can therefore be listed, printed with what they expect, compared with Autobahn's and h2spec's cases, and exported to a language-independent form generated from the Rust, so the data comes out of the Rust rather than JSON being transformed into Rust. Upstream corpora are vendored, not dependencies: local copies are committed with their source revision and licence, nothing fetches upstream data at build or test time, and a Bake task updates them at a named revision. How vendored files become named tests, and what becomes of the whole-corpus run, are questions 11 and 12. See [writing cases](#writing-cases) and [corpora](#corpora).
4. **One reference model per protocol.** Withdrawn as not necessary. The first draft proposed moving base-http-websocket's fuzz oracle, which has its own model of RFC 6455's rules ([`oracle.rs`](https://github.com/base-rs/base-http/blob/ceba6e3157bfe300b0842d2187da6d5002d486fc/crates/websocket/src/oracle.rs)), onto the suite's model. Nothing upstream or in this design requires it, so the oracle stays as it is; base-http can revisit it on its own. With the WebSocket suite now in base-http's workspace, the oracle may use the suite's model as a development dependency if base-http chooses, which the independence rules allow, but nothing here asks it to.
5. **Grading non-strict verdicts under `cargo test`.** Decided by the user on 2026-12-26, as recommended, option (b). In the user's words: "I think I prefer strict to begin with unless there is a good reason to deviate." A non-strict verdict, a missed `SHOULD` or a weaker alternative the RFC allows, fails the ordinary run unless the implementation lists that case with a reason, as h2spec's strict mode fails its `SHOULD` cases; grading starts strict, and a deviation from strict needs a stated good reason. A listed case that passes fails, so the list stays true. This matches base-http's WebSocket design's rule for its Autobahn evidence, "every case is OK, or NON-STRICT or INFORMATIONAL with a recorded reason". The alternative, (a), grading non-strict as Autobahn does, a conforming result that never fails, was not chosen.
6. **Licence of ported Autobahn cases.** Proposed as settled, by upstream's licence. Apache-2.0 §4 lets a derivative work be distributed with the licence, notices on modified files and a statement of changes, so the ports are derived works with Apache-2.0 notices, and `base-http-websocket-conformance`, now in base-http's workspace, declares `MIT AND Apache-2.0` while the rest of base-http stays MIT; Autobahn has no NOTICE file to carry. Writing the cases afresh from Autobahn's descriptions to stay MIT alone, or a separate Apache-2.0 crate, would each be Base's own choice, and the first loses the fidelity the port is for.
7. **Shared expansion with `base-scheduler-conformance`.** Proposed as settled: no shared code. Sharing would be a new opinion with no upstream or need behind it; it can be extracted if both expansions turn out identical.
8. **Black-box clients.** Proposed as settled, by upstream. WebSocket clients use Autobahn's URL protocol, as `fuzzingserver` drives them; HTTP clients are commands run as h2specd's `--exec` runs them, once per case with that case's URL appended, each case on its own port, without consulting the exit status ([`specd.go`](https://github.com/summerwind/h2spec/blob/master/spec/specd.go#L155-L190)). The first draft's `CONFORMANCE_CASE` variable and exit status 127, from the QUIC interop runner, are dropped, since support is declared and h2specd has neither. Beyond h2specd, by the user's decision on question 15, an HTTP client command also writes what its application received to standard output, as one JSON object, so the suite can check what it delivers.
9. **The WebSocket milestone if the suite lags.** Proposed as settled, by a decision already made. base-http's WebSocket design decided step 2's exit evidence, Autobahn; this design leaves it as it is, and the suite joins the evidence when it passes, so the milestone never waits on the suite. The first draft's recommendation, that step 2 wait for the suite, would have changed a decided design.
10. **Publishing.** Decided by the user on 2026-12-26, as recommended, option (a). In the user's words: "Yes, published." The core, the task crate and each suite are published to crates.io once each is usable, each from the repository it lives in, as `base-scheduler-conformance` is, so implementations outside Base can depend on them by version. There is no cross-check gate: the first draft's gate, each suite unpublished until its cross-check is complete, was removed by the decision on question 15. Upstream publishes its tools likewise, Autobahn on PyPI and h2spec as released binaries.
11. **Named tests for vendored corpora.** Decided by the user on 2026-12-26, as recommended: `conformance:corpus:update` also writes the committed case list, a generated Rust file of macro invocations, one per vendored file, with a self-test that the list matches the directory. The alternatives were a hand-written list and a build script reading the vendored files. Renamed from `corpus:update` to `conformance:corpus:update` on 2026-12-27 by the user, because Bake's convention is one namespace per package and a bare `corpus:` would be ambiguous with fuzz corpora. On the same day the user kept the generated names flat, `hpack_test_case::nghttp2_story_00` rather than `hpack_test_case::nghttp2::story_00`: the section is the corpus's declared name with hyphens as underscores, `hpack_test_case` for `hpack-test-case`, and the case is the file's path in the corpus without its extension, its directories and stem joined by `_`, `nghttp2_story_00` for `nghttp2/story_00.json`.
12. **The whole hpack-test-case corpus.** Decided by the user on 2026-12-26. The first draft's recommendation, an opt-in `corpus:test` task running the whole corpus outside the ordinary run, was not accepted: no conformance run is opt-in, updating stays automated by the Bake task, and there are no Git submodules. On the remainder, what the suite vendors, the user chose the whole corpus: all 478 files, vendored as plain files and run in every ordinary run, because that is what upstream has. In the user's words: "I think vendoring 478 files is not that bad," and "just doing what upstream has makes sense to me." The 18 static-table names that no story uses get hand-written cases. The measurements in [corpora](#measurements-of-hpack-test-case) record the costs; the selection and the compressed archive measured beside it were not adopted.
13. **Granularity of features.** Decided by the user on 2026-12-26: no fine-grained features. In the user's words: "let's just settle what it means to support per-message deflate and then run those tests. We don't need fine grained features IMHO." Features are one per extension or capability, without parameters; each suite defines what supporting a feature means, following upstream; permessage-deflate's definition is settled when its cases are written in WebSocket step 3, from RFC 7692 and Autobahn's sections 12 and 13 as they are; and an implementation that declares a feature runs all its cases. The first draft's recommendation, features with parameters such as window sizes, was not accepted. The user decided the same day that base-http-websocket supports every window size RFC 7692 allows, in both directions, with and without context takeover, with 12 bits only Base's default in what it asks for, as [optional features](#optional-features-and-the-ordinary-run) records.
14. **TLS and the layer.** Proposed as settled, by upstream. h2spec and h2specd take TLS as a property of the connection, their `--tls` flag, and Autobahn as a `wss://` URL; no upstream suite has an in-memory TLS form. So TLS is a property of the wire target, declared with it in the suite macro's invocation or the runner's configuration; a target that speaks TLS runs the TLS cases, which must pass, and one that does not reports them unimplemented, as an undeclared feature's. The HPACK codec suite has no TLS cases. Since the decision on [question 2](#open-questions), no in-process form remains for TLS to be absent from.
15. **The additions flagged removable.** Decided by the user on 2026-12-26, item by item. (1) Checking what an HTTP implementation delivers is kept, modelled on rack-conform: "I don't have a strong opinion about this but IIUC, validating the response (including chunking) makes sense, e.g. see rack-conform that I created for Ruby." A server hosts the suite's conform application and the suite checks what reaches the wire, chunking included; a client reports what its application received. (2) One fail verdict is kept, with a nested reason on every failure: "Yes, those are all failures, but having logging per test so that the reason why it failed is reasonable. For example, how sus works (nested expectations)." (3) The WebSocket Origin cases are removed, and Origin policy is tested in base-http-websocket's own tests: "Okay, if this is not something that's specified by RFCs/specs, then I see no need for that to be in a conformance test, but it would make sense to test it in the crates own integration / unit tests." (4) The HTTP/2 abuse-limit cases are removed, to base-http's own tests: "Seems reasonable, these are not conformance tests." (5) The publishing gate is removed: "Fair." See [additions beyond upstream](#additions-beyond-upstream), [the interface under test](#the-interface-under-test) and [writing cases](#writing-cases).
