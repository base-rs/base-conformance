// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The echo suite's generated tests, run against in-process servers as an implementation's tests would run its suite.

use crate::in_process::{EchoServer, Faults};
use crate::protocol::Echo;
use base_conformance::{CaseRun, Completed};

/// A server supporting upper case, and declaring it.
mod correct {
    use super::*;

    fn run(case: CaseRun<Echo>) -> Completed<Echo> {
        case.run(&mut EchoServer::correct())
    }

    crate::echo_server_tests! { run: run, features: [Upper] }
}

/// A server without upper case: its cases are unimplemented, and the case that checks it is declined runs.
mod without_upper {
    use super::*;

    fn run(case: CaseRun<Echo>) -> Completed<Echo> {
        case.run(&mut EchoServer::new(false, Faults::default()))
    }

    crate::echo_server_tests! { run: run }
}

/// A server that reverses what it echoes, listing the verdicts that follow, each with its reason.
mod reversing {
    fn run(
        case: base_conformance::CaseRun<crate::protocol::Echo>,
    ) -> base_conformance::Completed<crate::protocol::Echo> {
        case.run(&mut crate::in_process::EchoServer::new(
            false,
            crate::in_process::Faults {
                reverses: true,
                ..Default::default()
            },
        ))
    }

    mod suite {
        crate::echo_server_tests! {
            run: super::run,
            features: [],
            expect: {
                echoes_a_line: failing("reverses each line"),
                echoes_in_pieces: failing("reverses each line"),
                answers_size: non_strict("reverses its answer to SIZE?, so the size cannot be read"),
            },
        }
    }
}
