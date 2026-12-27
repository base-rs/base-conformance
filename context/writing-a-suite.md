# Writing a Suite

This guide explains how a conformance suite is built on `base-conformance`: its protocol, its cases, the macros that make each case a named test of an implementation, and the optional wire driver, export and runner.

## Where a suite lives

A suite is a crate of its own in the workspace of its protocol's implementation, named after the implementation with `-conformance`, such as `base-http-websocket-conformance` for a WebSocket suite beside `base-http-websocket`. The implementation depends on it only as a development dependency, by path and version. The suite depends on `base-conformance`, on another suite only for its reference model, and on protocol-independent libraries, never on the implementation it tests. Its manifest names what it must not reach, and `cargo bake conformance:check`, from `bake-conformance`, enforces the rule:

```toml
[package.metadata.conformance]
forbidden = ["base-http", "base-http-websocket"]
```

## The protocol

A suite's `Protocol` gives the model its vocabulary: the frames the test peer sends, the observations it reads, the patterns that judge them, the handshake that opens a connection, and the optional features an implementation may declare. Here, a server echoes each line it is sent:

```rust
use base_conformance::*;
use std::fmt;
use std::time::Duration;

#[derive(Debug)]
pub enum Lines {}

/// The optional features of the protocol, which an implementation declares when it supports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
	Upper,
}

impl base_conformance::Feature for Feature {
	const ALL: &'static [Self] = &[Self::Upper];

	fn name(&self) -> &'static str {
		"upper"
	}
}

/// What a case expects to observe.
#[derive(Debug)]
pub enum Line {
	Is(&'static str),
}

impl fmt::Display for Line {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Is(line) => write!(formatter, "the line {line:?}"),
		}
	}
}

impl Pattern<Lines> for Line {
	type State = ();

	fn observe(&self, _: &mut (), event: &Event<Lines>, _: &Captures) -> Progress {
		match (self, event) {
			(Self::Is(expected), Event::Observed(line)) if line == expected => Progress::Matched(None),
			(_, Event::Observed(line)) => Progress::Mismatched(Reason::new(format!("{self}")).with_observed(format!("{line:?}"))),
			(_, event) => Progress::Mismatched(Reason::new(format!("{self}")).with_observed(format!("{event:?}"))),
		}
	}
}

impl Protocol for Lines {
	const NAME: &'static str = "lines";
	const TIMEOUT: Duration = Duration::from_secs(1);
	type Feature = Feature;
	type Handshake = ();
	type Frame = &'static str;
	type Observation = String;
	type Report = String;
	type Pattern = Line;

	fn handshake(_: &(), _: Role, _: &[Feature]) -> Vec<Step<Self>> {
		vec![connect()]
	}
}

/// A case is data: its metadata, with the requirement it checks, and its steps.
pub fn echoes_a_line() -> Case<Lines> {
	Case::server("echoes_a_line")
		.reference(Section::new("Lines", "2"), Level::Must, "the server MUST echo each line")
		.steps([open(()), send("hello"), expect(Line::Is("hello"))])
}

assert_eq!(echoes_a_line().identifier(), "echoes_a_line");
```

The suite's own `Feature` enum shadows the trait of that name that the glob import brings in, so its `impl` names the trait in full as `base_conformance::Feature`; naming the enum `Feature` keeps its test macro's path to a declared feature, below, as short as `$crate::Feature::Upper`.

A case's identifier is unique among the suite's cases of its role, since a case is named by its role and identifier: a suite that runs an upstream case in both roles, as Autobahn's are, gives both copies upstream's name, and an implementation invokes each role's test macro in a module of its own. A case's origin names where it comes from, its specification by default, or an upstream suite or corpus with `Origin::upstream`, as a ported Autobahn case gives its identifier. A case the model cannot express is written as a function over the `Session`, with the reason, and is exported with its metadata only.

## Case lists and tests

A suite writes each case list once, in a hidden macro that passes its mode to `expand_cases!`, and builds on it a public test macro, for implementations, and a listing function, for the runner and export. The suite re-exports this crate as `__base_conformance`, hidden, so its macros reach it from the implementation's crate:

```text
#[doc(hidden)]
pub use base_conformance as __base_conformance;

#[doc(hidden)]
#[macro_export]
macro_rules! __server_cases {
    ($($mode:tt)*) => {
        $crate::__base_conformance::expand_cases! { ($($mode)*) protocol: $crate::Lines;
            echoing {
                echoes_a_line => $crate::echoes_a_line(),
            }
        }
    };
}

#[macro_export]
macro_rules! server_tests {
    (run: $($run:tt)::+ $(, features: [$($feature:ident),* $(,)?])? $(, expect: { $($expect:tt)* })? $(,)?) => {
        $crate::__server_cases! { tests { run: $($run)::+, features: [$($($crate::Feature::$feature),*)?], expect: { $($($expect)*)? } } }
    };
}

pub fn server_cases() -> Vec<base_conformance::Case<Lines>> {
    __server_cases!(list)
}
```

In `list` mode the expansion is the cases themselves:

```rust
# use base_conformance::*;
# #[derive(Debug)]
# pub enum Lines {}
# #[derive(Debug)]
# pub struct Line;
# impl std::fmt::Display for Line { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("a line") } }
# impl Pattern<Lines> for Line { type State = (); fn observe(&self, _: &mut (), _: &Event<Lines>, _: &Captures) -> Progress { Progress::Pending } }
# impl Protocol for Lines {
#     const NAME: &'static str = "lines";
#     const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
#     type Feature = NoFeature;
#     type Handshake = ();
#     type Frame = &'static str;
#     type Observation = String;
#     type Report = String;
#     type Pattern = Line;
#     fn handshake(_: &(), _: Role, _: &[NoFeature]) -> Vec<Step<Self>> { vec![connect()] }
# }
fn echoes_a_line() -> Case<Lines> {
	Case::server("echoes_a_line").steps([open(()), send("hello"), expect(Line)])
}

let cases: Vec<Case<Lines>> = base_conformance::expand_cases! { (list) protocol: Lines;
	echoing {
		echoes_a_line => echoes_a_line(),
	}
};
assert_eq!(cases.len(), 1);
```

An implementation invokes the test macro in its own tests, with its runner function, the features it declares, and the verdicts other than a pass it expects, each with its reason. Each case becomes a `#[test]` named after it, in a module per section, and a generated `listed_verdicts` test builds every case, one at a time, and checks the expectations against them, so that every builder in the suite's list runs, as the suite's own coverage counts it:

```text
mod conformance {
    lines_conformance::server_tests!(run: super::run_server, features: [Upper], expect: {
        echoes_a_line: non_strict("answers after a delay"),
    });
}
```

A case for an undeclared feature is reported unimplemented and not run; a case listed as expected but now passing fails, so the list stays true; `unimplemented` cannot be listed. No case is `#[ignore]`d, so a case that is unimplemented or does not apply passes its test and prints why on standard output, which `cargo test` shows only with `--nocapture`; the runner's report records its verdict.

## Grading

The same rules apply wherever a case runs, through a `Declaration` of the implementation's features and expected verdicts:

```rust
use base_conformance::*;

let declaration: Declaration<NoFeature> = Declaration::new([], [ExpectedVerdict::non_strict("answers_late", "answers after its timeout")]);
assert!(declaration.grade("echoes_a_line", &Verdict::Pass).is_ok());
assert!(declaration.grade("answers_late", &Verdict::NonStrict(Reason::new("answered late"))).is_ok());
// A non-strict verdict that is not listed fails, as h2spec's strict mode does.
assert!(declaration.grade("echoes_a_line", &Verdict::NonStrict(Reason::new("answered late"))).is_err());
// A listed case that now passes fails, saying the entry should be removed.
assert!(declaration.grade("answers_late", &Verdict::Pass).is_err());
```

## Running over the wire

With the `network` feature, a wire suite implements `WireProtocol`, giving the schemes of its servers' URLs, its codec for a connection to a server, made from the server's `ServerUrl`, and for one from a client, and the URL a client under test is given, and its runner functions run cases over real sockets. The server's codec sends the URL's `authority()` and `request_target()` where the protocol sends them, such as an opening handshake's `Host` field and request line, so that a case's frames need not know them. `ServerCase::run` runs a case against a server on the calling thread, given by its address, which is named by the address under the protocol's first scheme without TLS, or with it over TLS, or else its first scheme, which fails the case as its TLS is not the target's, and requested at `/`, or by a `ServerTarget` with its URL; `ClientCase` binds a loopback listener for the case, gives the client its URL, and judges what the client reports. With the `runner` feature as well, `ClientCase::on` runs a client case on a `Connection` the suite accepted, decoding first what the suite read from it to route it. With the `tls` feature, both carry rustls configurations the caller supplies, with its cryptographic provider.

```text
fn run_server(case: ServerCase<Lines>) -> Completed<Lines> {
    let server = start_server();
    case.run(server.address())
}
```

## Export and the runner

With the `export` feature, `export::Export` writes a suite's cases as JSON with the versioned schema in `schema/export.json`, each frame with the bytes the suite's reference `Encoder` makes of it, for implementations in other languages or a Lean model; `server_url` records the URL of the server the server cases' frames are encoded for, as the runner's `export` encodes them for `localhost` under the protocol's first scheme. With the `runner` feature, a suite builds its own binary on `runner::Runner`, as Autobahn and h2spec are each one tool for their protocol: `run` against a server's URL or a client command, `list`, `export`, and `compare` with an upstream's report by origin. A suite whose client under test connects to one listener for each case, as Autobahn's `fuzzingserver` drives one, routes it itself with `Runner::clients`, given `run`'s options but the target, the listener's authority and the routing's name, and drives the `ClientRun` it gives. It accepts each connection, reads the request it routes by with the connection's `read_until`, and either answers it itself by the case's `CaseState`, 404 for a case not offered and 409 for one that has run, or runs the case on it with `ClientRun::run`; `finish` ends the run, failing each case not run, and the binary exits with `runner::exit_code`. An error from reading, writing or accepting ends only that connection, or, from a listener that failed, only that attempt, so the suite logs it and accepts the next; only `Ok(None)` from `accept`, once the client has stopped connecting for `--client-connect-time-limit`, ends the wait, and only errors from `run` and `finish` end the run. Such a suite dispatches its own command, such as `clients`, gives `Runner::execute` only the runner's commands, `run`, `list`, `export` and `compare`, and refuses any other with the usage of them all, `runner::usage`, given its own commands, whose options can end with `runner::ROUTED_USAGE`; `Runner::execute` would refuse it with the runner's commands alone.

```text
let mut run = runner.clients(arguments, "localhost:9001", "native")?;
let listener = TcpListener::bind("localhost:9001")?;
while let Some(connection) = run.accept(&listener).transpose() {
    let Ok(mut connection) = connection.inspect_err(log) else { continue };
    let deadline = Instant::now() + Duration::from_secs(2);
    if connection.read_until(has_head, 8192, deadline).inspect_err(log).is_err() {
        continue;
    }
    match route(connection.read()) {
        Route::Case(id) if run.state(&id) == CaseState::Pending => run.run(&id, connection)?,
        other => { let _ = connection.write_all(&reply(&run, other), deadline).inspect_err(log); }
    }
}
let success = run.finish(&mut std::io::stdout())?;
```

```text
fn main() -> std::process::ExitCode {
    Runner::new(lines_conformance::server_and_client_cases).client_report(read_report).main()
}
```

## Vendored corpora

A corpus that is data by nature, such as hpack-test-case, is vendored in the suite's `fixtures/NAME` directory and updated by `cargo bake conformance:corpus:update NAME --revision REVISION`, as the suite declares it in `[package.metadata.conformance.corpus.NAME]`; see the `bake-conformance` readme. The task writes the committed case list: a module with each file compiled in as a `CorpusFile`, and a hidden macro that appends a case per file, made by the suite's function, to the suite's case list. That macro expands in the implementation's crate and names the list and the function through `$crate`, so the list must be a public module, `pub mod hpack_test_case;`, and the function `case` names must be public too. Each file is one named test in the list's section, such as `hpack_test_case::nghttp2_story_00`: the section is the corpus's declared name with hyphens as underscores, `hpack_test_case` for `hpack-test-case`, and the case is the file's path in the corpus without its extension, its directories and stem joined by `_`, `nghttp2_story_00` for `nghttp2/story_00.json`, with `_` for any character other than a letter or digit. The case's identifier is that name, unique among the suite's cases of its role, so expectations and `--case` name it as `nghttp2_story_00`; see the `bake-conformance` readme for the rest of the rules.
