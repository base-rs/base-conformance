// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The echo suite: its cases, its case list, and its test macro, written as a suite in another crate writes them.

use crate::protocol::{Echo, Feature, Frame, Hello, Pattern};
use base_conformance::*;

fn section(number: &'static str) -> Section {
    Section::new("Echo", number)
}

pub mod cases {
    use super::*;

    pub fn echoes_a_line() -> Case<Echo> {
        Case::server("echoes_a_line")
            .reference(section("2"), Level::Must, "the server MUST echo each line")
            .steps([
                open(Hello::default()),
                send(Frame::Line("hello")),
                expect(Pattern::Line("hello")),
            ])
    }

    pub fn echoes_in_pieces() -> Case<Echo> {
        Case::server("echoes_in_pieces")
            .reference(
                section("2"),
                Level::Must,
                "the server MUST echo each line, however it arrives",
            )
            .steps([
                open(Hello::default()),
                transmit(Transmission::new().frame(Frame::Line("hello")).split([2])),
                expect(Pattern::Line("hello")),
            ])
    }

    pub fn answers_size() -> Case<Echo> {
        Case::server("answers_size")
            .reference(
                section("2.1"),
                Level::Should,
                "the server SHOULD answer SIZE? with its size",
            )
            .steps([
                open(Hello::default()),
                send(Frame::Line("SIZE?")),
                capture("size", Pattern::Size),
                send(Frame::Filler(Integer::captured("size"))),
                expect(Pattern::LineOfLength(Integer::captured("size"))),
            ])
    }

    pub fn upper_case() -> Case<Echo> {
        Case::server("upper_case")
            .reference(
                section("3"),
                Level::Must,
                "a server that agrees to upper case MUST echo in upper case",
            )
            .feature(Feature::Upper)
            .steps([
                open(Hello { upper: true }),
                send(Frame::Line("abc")),
                expect(Pattern::Line("ABC")),
            ])
    }

    pub fn declines_upper() -> Case<Echo> {
        Case::server("declines_upper")
            .reference(
                section("3"),
                Level::Must,
                "a server without upper case MUST decline it",
            )
            .when_undeclared(Feature::Upper)
            .steps([
                open(Hello { upper: true }),
                send(Frame::Line("a")),
                expect(Pattern::Line("a")),
            ])
    }

    pub fn closes_on_quit() -> Case<Echo> {
        Case::server("closes_on_quit")
            .reference(section("4"), Level::Must, "the server MUST close on QUIT")
            .origin(Origin::upstream("Echo suite", "4.1"))
            .steps([
                open(Hello::default()),
                send(Frame::Line("QUIT")),
                expect_closed(),
            ])
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! __echo_server_cases {
	($($mode:tt)*) => {
		$crate::__base_conformance::expand_cases! { ($($mode)*) protocol: $crate::protocol::Echo;
			section_2 {
				echoes_a_line => $crate::suite::cases::echoes_a_line(),
				echoes_in_pieces => $crate::suite::cases::echoes_in_pieces(),
				answers_size => $crate::suite::cases::answers_size(),
			}
			section_3 {
				upper_case => $crate::suite::cases::upper_case(),
				declines_upper => $crate::suite::cases::declines_upper(),
			}
			section_4 {
				closes_on_quit => $crate::suite::cases::closes_on_quit(),
			}
		}
	};
}

#[macro_export]
macro_rules! echo_server_tests {
	(run: $($run:tt)::+ $(, features: [$($feature:ident),* $(,)?])? $(, expect: { $($expect:tt)* })? $(,)?) => {
		$crate::__echo_server_cases! { tests { run: $($run)::+, features: [$($($crate::protocol::Feature::$feature),*)?], expect: { $($($expect)*)? } } }
	};
}

/// Every case of the echo suite, for listings.
pub fn server_cases() -> Vec<Case<Echo>> {
    crate::__echo_server_cases!(list)
}

#[test]
fn lists_every_case() {
    let identifiers: Vec<String> = server_cases()
        .iter()
        .map(|case| case.identifier().to_owned())
        .collect();
    assert_eq!(
        identifiers,
        [
            "echoes_a_line",
            "echoes_in_pieces",
            "answers_size",
            "upper_case",
            "declines_upper",
            "closes_on_quit"
        ]
    );
}
