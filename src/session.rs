// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::transcript::EventDescription;
use crate::expect::Alternatives;
use crate::step::Seconds;
use crate::{
    Alternative, Body, Captures, Case, Event, Exchange, Expect, Expected, Level, Otherwise,
    Pattern, Progress, Protocol, Reason, Record, Role, SendError, Step, Then, Transcript, Verdict,
};

/// The interpreter's step interface over one connection to the implementation under test.
///
/// The interpreter runs a case's steps through a session; a fallback case, written as a function, uses the same session directly.
pub struct Session<'e, P: Protocol> {
    exchange: &'e mut dyn Exchange<P>,
    role: Role,
    features: &'e [P::Feature],
    level: Level,
    captures: Captures,
    transcript: Transcript<P>,
}

/// What a step leaves the case to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Continue with the next step, having earned the verdict: the case's verdict is the worst it earns.
    Continue(Verdict),
    /// End the case with the verdict.
    End(Verdict),
}

impl<'e, P: Protocol> Session<'e, P> {
    /// A session over `exchange`, for a case at `level` with the implementation in `role`, declaring `features`.
    pub fn new(
        exchange: &'e mut dyn Exchange<P>,
        role: Role,
        features: &'e [P::Feature],
        level: Level,
    ) -> Self {
        Self {
            exchange,
            role,
            features,
            level,
            captures: Captures::new(),
            transcript: Transcript::new(),
        }
    }

    /// The role of the implementation under test.
    pub fn role(&self) -> Role {
        self.role
    }

    /// The features the implementation declares.
    pub fn features(&self) -> &[P::Feature] {
        self.features
    }

    /// The values captured so far.
    pub fn captures(&self) -> &Captures {
        &self.captures
    }

    /// The values captured so far, for a fallback case that captures values itself.
    pub fn captures_mut(&mut self) -> &mut Captures {
        &mut self.captures
    }

    /// What has been exchanged so far.
    pub fn transcript(&self) -> &Transcript<P> {
        &self.transcript
    }

    /// Ends the session, returning its transcript.
    pub fn into_transcript(self) -> Transcript<P> {
        self.transcript
    }

    /// The next event within `duration`, recorded in the transcript, or `None` when nothing arrives in time. For fallback cases.
    ///
    /// # Panics
    ///
    /// Before the case has connected, which is a mistake in the case: nothing could arrive, and a case that expects nothing would pass without a connection.
    pub fn receive(&mut self, duration: std::time::Duration) -> Option<&Event<P>> {
        assert!(
            self.exchange.connected(),
            "`receive` follows a step that connects"
        );
        let deadline = self.exchange.deadline(duration);
        let event = self.exchange.receive(&deadline, &mut self.transcript)?;
        let at = self.exchange.elapsed();
        Some(self.transcript.push_event(at, event))
    }

    /// Runs steps in order, as the interpreter runs a case's steps, numbering them under `label` in reasons and the transcript.
    pub fn run_steps(&mut self, label: &'static str, steps: &[Step<P>]) -> Flow {
        let mut earned = Verdict::Pass;
        for (index, step) in steps.iter().enumerate() {
            let number = index + 1;
            let at = self.exchange.elapsed();
            self.transcript.push(at, Record::Step { label, number });
            let within = |reason: Reason| {
                Reason::new(format!("{label} {number}: {step}")).with_nested(reason)
            };
            match self.run(step) {
                Flow::Continue(verdict) => earned = earned.worse(verdict.map_reason(within)),
                Flow::End(verdict) => return Flow::End(earned.worse(verdict.map_reason(within))),
            }
        }
        Flow::Continue(earned)
    }

    /// Runs one step.
    pub fn run(&mut self, step: &Step<P>) -> Flow {
        if step.uses_connection() && !self.exchange.connected() {
            // Nothing can be sent or observed without a connection: the case is missing its `connect` or `open`.
            return Flow::End(Verdict::Fail(
                Reason::new("the connection")
                    .with_expected("a step that connects first")
                    .with_observed("not connected"),
            ));
        }
        match step {
            Step::Connect => self.connect(),
            Step::Open(handshake) => match self.connect() {
                Flow::Continue(_) => {
                    // The handshake is the case's precondition: an implementation that declines a feature it declares fails, as an unmet `MUST` does, whatever the case's own level.
                    let steps = P::handshake(handshake, self.role, self.features);
                    let level = std::mem::replace(&mut self.level, Level::Must);
                    let flow = self.run_steps("handshake step", &steps);
                    self.level = level;
                    flow
                }
                ended => ended,
            },
            Step::Send(transmission) => {
                match self
                    .exchange
                    .send(transmission, &self.captures, &mut self.transcript)
                {
                    Ok(()) => Flow::Continue(Verdict::Pass),
                    Err(SendError::Encoding(reason)) => {
                        Flow::End(Verdict::Fail(Reason::new("encoding").with_nested(reason)))
                    }
                    Err(SendError::Transport(reason)) => self.note(reason),
                }
            }
            Step::Wait(duration) => {
                self.exchange.wait(*duration);
                Flow::Continue(Verdict::Pass)
            }
            Step::CloseSending => match self.exchange.close_sending(&mut self.transcript) {
                Ok(()) => Flow::Continue(Verdict::Pass),
                Err(reason) => self.note(reason),
            },
            Step::Expect(expect) => self.expect(expect, false),
            Step::ExpectNothing(duration) => {
                let deadline = self.exchange.deadline(*duration);
                match self.exchange.receive(&deadline, &mut self.transcript) {
                    None => Flow::Continue(Verdict::Pass),
                    Some(event) => {
                        let reason = Reason::new(format!("for {}", Seconds(*duration)))
                            .with_expected("nothing")
                            .with_observed(EventDescription(&event));
                        self.record(event);
                        Flow::End(self.level.unmet(reason))
                    }
                }
            }
            Step::Report(expect) => self.expect(expect, true),
        }
    }

    fn connect(&mut self) -> Flow {
        match self.exchange.connect(&mut self.transcript) {
            Ok(()) => Flow::Continue(Verdict::Pass),
            // Without a connection the case cannot check what it states, whatever its level.
            Err(reason) => Flow::End(Verdict::Fail(Reason::new("connect").with_nested(reason))),
        }
    }

    fn note(&mut self, reason: Reason) -> Flow {
        let at = self.exchange.elapsed();
        self.transcript
            .push(at, Record::Note(reason.to_string().into()));
        Flow::Continue(Verdict::Pass)
    }

    fn record(&mut self, event: Event<P>) {
        let at = self.exchange.elapsed();
        self.transcript.push(at, Record::Observed(event));
    }

    fn expect(&mut self, expect: &Expect<P>, report: bool) -> Flow {
        let window = expect.window.unwrap_or(P::TIMEOUT);
        let deadline = self.exchange.deadline(window);
        let mut states: Vec<State<'_, P>> = expect.alternatives.iter().map(State::new).collect();
        loop {
            let event = if report {
                self.exchange.report(&deadline).map(Event::Report)
            } else {
                self.exchange.receive(&deadline, &mut self.transcript)
            };
            let Some(event) = event else {
                return self.timed_out(expect, window, states, "nothing that matched");
            };
            let at = self.exchange.elapsed();
            let event = self.transcript.push_event(at, event);
            let closed = matches!(event, Event::Closed(_));
            for (alternative, state) in expect.alternatives.iter().zip(&mut states) {
                if let Some(value) = state.observe(event, &self.captures) {
                    return self.matched(alternative, value);
                }
            }
            if states.iter().all(State::is_mismatched) {
                let mut reasons = states.into_iter().filter_map(State::detail);
                let reason = if expect.alternatives.len() == 1 {
                    reasons.next().expect("the alternative mismatched")
                } else {
                    reasons.fold(Reason::new("no alternative matched"), Reason::with_nested)
                };
                return Flow::End(self.level.unmet(reason));
            }
            // Nothing arrives after the transport closes, so an alternative still pending never matches: waiting out the window would only repeat the closure.
            if closed {
                return self.timed_out(
                    expect,
                    window,
                    states,
                    "the transport closing before anything matched",
                );
            }
        }
    }

    fn matched(&mut self, alternative: &Alternative<P>, value: Option<crate::Value>) -> Flow {
        if let Some(name) = alternative.capture {
            match value {
                Some(value) => self.captures.set(name, value),
                None => {
                    return Flow::End(Verdict::Fail(
                        Reason::new(format!("capture `{name}`"))
                            .with_expected(format!("a value from {}", alternative.expected))
                            .with_observed("none"),
                    ));
                }
            }
        }
        match &alternative.then {
            Then::Continue(verdict) => Flow::Continue(verdict.clone()),
            Then::End(verdict) => Flow::End(verdict.clone()),
        }
    }

    fn timed_out(
        &self,
        expect: &Expect<P>,
        window: std::time::Duration,
        states: Vec<State<'_, P>>,
        observed: &'static str,
    ) -> Flow {
        match &expect.otherwise {
            Otherwise::Continue => Flow::Continue(Verdict::Pass),
            Otherwise::End(verdict) => Flow::End(verdict.clone()),
            Otherwise::Requirement => {
                let reason = Reason::new(format!("within {}", Seconds(window)))
                    .with_expected(Alternatives(&expect.alternatives))
                    .with_observed(observed);
                Flow::End(
                    self.level.unmet(
                        states
                            .into_iter()
                            .filter_map(State::detail)
                            .fold(reason, Reason::with_nested),
                    ),
                )
            }
        }
    }
}

/// Runs `case` through `exchange`, with the implementation declaring `features`, and returns its verdict and transcript.
pub(crate) fn interpret<P: Protocol>(
    case: &Case<P>,
    exchange: &mut dyn Exchange<P>,
    features: &[P::Feature],
) -> (Verdict, Transcript<P>) {
    let metadata = case.metadata();
    let mut session = Session::new(exchange, metadata.role, features, metadata.level());
    let verdict = match case.body() {
        Body::Steps(steps) => match session.run_steps("step", steps) {
            Flow::Continue(verdict) | Flow::End(verdict) => verdict,
        },
        Body::Function(function) => function.call(&mut session),
    };
    // A case no requirement applies to records behaviour: it passes as informational, however it ends.
    let verdict = match verdict {
        Verdict::Pass if metadata.level() == Level::Informational => Verdict::informational(
            "no requirement applies; the behaviour is recorded in the transcript",
        ),
        verdict => verdict,
    };
    (
        verdict.map_reason(|reason| metadata.reason(reason)),
        session.into_transcript(),
    )
}

/// An alternative's progress while an expectation waits.
enum State<'a, P: Protocol> {
    Pattern(&'a P::Pattern, <P::Pattern as Pattern<P>>::State),
    Closed,
    Mismatched(Reason),
}

impl<'a, P: Protocol> State<'a, P> {
    fn new(alternative: &'a Alternative<P>) -> Self {
        match &alternative.expected {
            Expected::Pattern(pattern) => Self::Pattern(pattern, Default::default()),
            Expected::Closed => Self::Closed,
        }
    }

    /// Judges an event: the captured value, if any, when the alternative matched.
    fn observe(&mut self, event: &Event<P>, captures: &Captures) -> Option<Option<crate::Value>> {
        match self {
            Self::Pattern(pattern, state) => match pattern.observe(state, event, captures) {
                Progress::Pending => None,
                Progress::Matched(value) => Some(value),
                Progress::Mismatched(reason) => {
                    *self = Self::Mismatched(reason);
                    None
                }
            },
            Self::Closed => matches!(event, Event::Closed(_)).then_some(None),
            Self::Mismatched(_) => None,
        }
    }

    fn is_mismatched(&self) -> bool {
        matches!(self, Self::Mismatched(_))
    }

    /// Why the alternative did not match, if there is more to say than that it did not.
    fn detail(self) -> Option<Reason> {
        match self {
            Self::Pattern(pattern, state) => pattern.missing(&state),
            Self::Closed => None,
            Self::Mismatched(reason) => Some(reason),
        }
    }
}
