// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// Expands a suite's case list, for suite authors.
///
/// A suite writes each case list once, in a hidden macro of its own that passes its mode through to this one, and builds its public test macro and its listing function on that macro:
///
/// ```text
/// #[doc(hidden)]
/// #[macro_export]
/// macro_rules! __server_cases {
///     ($($mode:tt)*) => {
///         $crate::__base_conformance::expand_cases! { ($($mode)*) protocol: $crate::Echo;
///             section_1 {
///                 echoes_a_line => $crate::cases::echoes_a_line(),
///             }
///         }
///     };
/// }
///
/// #[macro_export]
/// macro_rules! server_tests {
///     (run: $($run:tt)::+ $(, features: [$($feature:ident),* $(,)?])? $(, expect: { $($expect:tt)* })? $(,)?) => {
///         $crate::__server_cases! { tests { run: $($run)::+, features: [$($($crate::Feature::$feature),*)?], expect: { $($($expect)*)? } } }
///     };
/// }
///
/// pub fn server_cases() -> Vec<base_conformance::Case<Echo>> {
///     __server_cases!(list)
/// }
/// ```
///
/// The suite re-exports this crate as `__base_conformance`, hidden, so that its macros reach this one through `$crate` from the implementation's crate. Each case is `name => expression`, where the expression builds the case named `name`, through `$crate` paths; cases are grouped in non-empty sections, which become modules.
///
/// In `tests` mode, the expansion imports the runner function as `__conformance_run`, generates `__conformance_declaration`, generates one `#[test]` per case in a module per section, and a `listed_verdicts` test that builds every case, one at a time, and checks the expectations against them, so that every case's builder runs, as the suite's own coverage counts it, and a case whose identifier is not its name is found. Each test builds its case, checks that the case's identifier is the test's name, skips it with a printed note when it does not apply to the declared features, hands it to the runner function as the type that function takes, and grades the outcome, failing with the case's nested reason and transcript. Expectations are `name: non_strict("reason")` or `name: failing("reason")`; `unimplemented` is refused, since an implementation says it does not support a feature by not declaring it.
///
/// A suite has a test macro per role, since a case is named by its role and identifier and a server case and a client case may share an identifier, and an implementation invokes each in a module of its own, such as `conformance::server` and `conformance::client`, where the generated names cannot collide.
///
/// In `list` mode, the expansion is a `Vec` of every case, for listings, export and the runner.
///
/// A corpus's case list is generated with its vendored files by `bake-conformance`'s `conformance:corpus:update`, as a hidden macro, such as `__hpack_test_case_corpus`, that appends the corpus's section to the arguments it is given and invokes the macro named first. The suite's case-list macro passes its arguments through it, before or after its own sections:
///
/// ```text
/// macro_rules! __cases {
///     ($($mode:tt)*) => {
///         $crate::__hpack_test_case_corpus! { ($crate::__base_conformance::expand_cases) ($($mode)*) protocol: $crate::Hpack;
///             static_table {
///                 encodes_age => $crate::cases::encodes_age(),
///             }
///         }
///     };
/// }
/// ```
///
/// Two corpora chain: the first is given the second's macro, `($crate::__second_corpus)`, followed by `($crate::__base_conformance::expand_cases)`.
#[macro_export]
macro_rules! expand_cases {
	(
		(tests { run: $($run:tt)::+, features: [$($feature:expr),* $(,)?], expect: { $($name:ident : $verdict:ident $reason:tt),* $(,)? } $(,)? })
		protocol: $protocol:ty;
		$($section:ident { $($case:ident => $value:expr),+ $(,)? })*
	) => {
		#[allow(unused_imports)]
		use $($run)::+ as __conformance_run;

		#[allow(dead_code)]
		fn __conformance_declaration() -> $crate::Declaration<<$protocol as $crate::Protocol>::Feature> {
			$crate::Declaration::new([$($feature),*], [$($crate::__expected_verdict!($name: $verdict $reason)),*])
		}

		#[test]
		fn listed_verdicts() {
			let cases: &[(&str, $crate::CaseBuilder<$protocol>)] = &[$($((stringify!($case), || $value)),+),*];
			$crate::__private::check(&__conformance_declaration(), cases);
		}

		$(
			mod $section {
				$(
					#[test]
					fn $case() {
						$crate::__private::test::<$protocol, _>(super::__conformance_declaration(), stringify!($case), $value, super::__conformance_run);
					}
				)+
			}
		)*
	};
	(
		(list)
		protocol: $protocol:ty;
		$($section:ident { $($case:ident => $value:expr),+ $(,)? })*
	) => {{
		let cases: ::std::vec::Vec<$crate::Case<$protocol>> = ::std::vec![$($($value),+),*];
		cases
	}};
}

/// One entry of an implementation's expectations, refusing entries that cannot be expectations.
#[doc(hidden)]
#[macro_export]
macro_rules! __expected_verdict {
	($case:ident: non_strict ($reason:expr)) => {
		$crate::ExpectedVerdict::non_strict(stringify!($case), $reason)
	};
	($case:ident: failing ($reason:expr)) => {
		$crate::ExpectedVerdict::failing(stringify!($case), $reason)
	};
	($case:ident: unimplemented $reason:tt) => {
		::std::compile_error!(::std::concat!("`", ::std::stringify!($case), "` cannot be listed as unimplemented: an implementation says it does not support a feature by not declaring it"))
	};
	($case:ident: $verdict:ident $reason:tt) => {
		::std::compile_error!(::std::concat!("`", ::std::stringify!($case), "` is listed as `", ::std::stringify!($verdict), "`: list `non_strict(\"reason\")` or `failing(\"reason\")`"))
	};
}
