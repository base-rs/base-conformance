// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The export of the echo suite and of cases using every part of the model, checked against the schema.

use crate::protocol::{Echo, EchoCodec, Feature, Frame, Hello, Pattern};
use base_conformance::export::{Export, SCHEMA, VERSION};
use base_conformance::*;
use serde_json::{Value as Json, json};

/// A case using every step, alternative and verdict the model has.
pub fn every_step() -> Case<Echo> {
    let closed = Reason::new("close")
        .with_expected("1000")
        .with_observed("1002")
        .with_upstream_grade("WRONG CODE")
        .with_nested(Reason::new("frame"));
    Case::client("every_step")
        .reference(
            Section::new("Echo", "5"),
            Level::Should,
            "a client SHOULD do everything",
        )
        .origin(Origin::base("shows every step"))
        .when_undeclared(Feature::Upper)
        .steps([
            connect(),
            open(Hello { upper: true }),
            transmit(
                Transmission::new()
                    .bytes("raw")
                    .frame(Frame::Line("a"))
                    .frame(Frame::Filler(Integer::Literal(2)))
                    .split([2, 4]),
            ),
            wait(milliseconds(5)),
            close_sending(),
            within(
                milliseconds(1500),
                [
                    on(Pattern::Line("a"), earn(Verdict::non_strict("late"))),
                    on_closed(end(Verdict::Fail(closed))),
                ],
            )
            .or_continue(),
            expect(Pattern::AnyLine).or_end(Verdict::informational("nothing")),
            capture("size", Pattern::Size),
            expect_nothing_for(milliseconds(10)),
            expect_report(Pattern::Reported("x")),
            send(Frame::Filler(Integer::captured("size").plus(1))),
            send(Frame::Line("after")),
            transmit(
                Transmission::new()
                    .frame(Frame::Line("chopped"))
                    .split_every(3),
            ),
        ])
}

pub fn fallback() -> Case<Echo> {
    Case::server("reacts")
        .origin(Origin::upstream("Echo suite", "9.1"))
        .feature(Feature::Upper)
        .function("reacts to each line as it arrives", |_| Verdict::Pass)
}

fn cases() -> Vec<Case<Echo>> {
    let mut cases = crate::suite::server_cases();
    cases.push(every_step());
    cases.push(fallback());
    cases
}

fn export(cases: &[Case<Echo>]) -> Json {
    serde_json::to_value(Export::new(cases, |_| EchoCodec::default())).unwrap()
}

#[test]
fn matches_the_schema() {
    let mut compiler = boon::Compiler::new();
    let url = "https://raw.githubusercontent.com/base-rs/base-conformance/main/schema/export.json";
    compiler
        .add_resource(url, serde_json::from_str(SCHEMA).unwrap())
        .unwrap();
    let mut schemas = boon::Schemas::new();
    let index = compiler.compile(url, &mut schemas).unwrap();
    let exported = export(&cases());
    if let Err(error) = schemas.validate(&exported, index) {
        panic!("{error:#}");
    }
    let mut broken = exported.clone();
    broken["cases"][0]["role"] = json!("peer");
    assert!(schemas.validate(&broken, index).is_err());
    // The URL of the server the server cases' frames are encoded for comes after the counts.
    let cases = cases();
    // Given twice, the later replaces the earlier.
    let served = Export::new(&cases, |_| EchoCodec::default())
        .server_url("echo://elsewhere/")
        .server_url("echo://localhost/");
    let text = serde_json::to_string(&served).unwrap();
    assert!(
        text.contains(r#""fallback_count":1,"server_url":"echo://localhost/","cases":["#),
        "{text}"
    );
    if let Err(error) = schemas.validate(&serde_json::from_str(&text).unwrap(), index) {
        panic!("{error:#}");
    }
}

#[test]
fn is_the_same_from_one_run_to_the_next() {
    assert_eq!(
        serde_json::to_string(&Export::new(&cases(), |_| EchoCodec::default())).unwrap(),
        serde_json::to_string(&Export::new(&cases(), |_| EchoCodec::default())).unwrap()
    );
}

#[test]
fn counts_the_cases_and_fallback_cases() {
    let cases = cases();
    let export = Export::new(&cases, |_| EchoCodec::default());
    assert_eq!((export.case_count(), export.fallback_count()), (8, 1));
    assert_eq!(
        format!("{export:?}"),
        "Export { suite: \"echo\", case_count: 8, fallback_count: 1 }"
    );
    let exported = serde_json::to_value(&export).unwrap();
    assert_eq!(exported["schema"], "base-conformance/export");
    assert_eq!(exported["version"], VERSION);
    assert_eq!(exported["suite"], "echo");
    assert_eq!(
        (
            exported["case_count"].as_u64(),
            exported["fallback_count"].as_u64()
        ),
        (Some(8), Some(1))
    );
}

#[test]
fn exports_frames_with_their_bytes_unless_they_depend_on_a_capture() {
    let exported = export(&[crate::suite::cases::answers_size()]);
    let case = &exported["cases"][0];
    assert_eq!(
        case,
        &json!({
            "identifier": "answers_size",
            "role": "server",
            "reference": {"document": "Echo", "section": "2.1", "level": "should", "text": "the server SHOULD answer SIZE? with its size"},
            "origin": {"kind": "specification"},
            "feature": null,
            "steps": [
                {"step": "open", "handshake": {"upper": false}},
                {"step": "send", "payloads": [{"frame": {"Line": "SIZE?"}, "bytes": "53495a453f0a"}], "split": {"at": []}},
                {
                    "step": "expect",
                    "window_seconds": null,
                    "alternatives": [{"expected": {"pattern": "Size", "description": "a size"}, "then": "continue", "verdict": {"kind": "pass"}, "capture": "size"}],
                    "otherwise": "requirement"
                },
                {"step": "send", "payloads": [{"frame": {"Filler": {"captured": "size", "offset": 0}}, "unencoded": "capture `size` was not set"}], "split": {"at": []}},
                {
                    "step": "expect",
                    "window_seconds": null,
                    "alternatives": [{"expected": {"pattern": {"LineOfLength": {"captured": "size", "offset": 0}}, "description": "a line of length size"}, "then": "continue", "verdict": {"kind": "pass"}, "capture": null}],
                    "otherwise": "requirement"
                }
            ]
        })
    );
}

#[test]
fn exports_every_part_of_the_model() {
    let exported = export(&[every_step(), fallback()]);
    let case = &exported["cases"][0];
    assert_eq!(case["role"], "client");
    assert_eq!(
        case["origin"],
        json!({"kind": "base", "reason": "shows every step"})
    );
    assert_eq!(case["feature"], json!({"undeclared": "upper"}));
    let steps = case["steps"].as_array().unwrap();
    let kinds: Vec<&str> = steps
        .iter()
        .map(|step| step["step"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "connect",
            "open",
            "send",
            "wait",
            "close_sending",
            "expect",
            "expect",
            "expect",
            "expect_nothing",
            "report",
            "send",
            "send",
            "send"
        ]
    );
    assert_eq!(steps[1]["handshake"], json!({"upper": true}));
    assert_eq!(
        steps[2],
        json!({"step": "send", "payloads": [{"bytes": "726177"}, {"frame": {"Line": "a"}, "bytes": "610a"}, {"frame": {"Filler": {"literal": 2}}, "bytes": "78780a"}], "split": {"at": [2, 4]}})
    );
    assert_eq!(steps[3]["duration_seconds"], 0.005);
    assert_eq!(steps[5]["window_seconds"], 1.5);
    assert_eq!(steps[5]["otherwise"], "continue");
    assert_eq!(
        steps[5]["alternatives"][0]["verdict"],
        json!({"kind": "non-strict", "reason": {"subject": "late", "expected": null, "observed": null, "upstream_grade": null, "nested": []}})
    );
    assert_eq!(steps[5]["alternatives"][1]["expected"], "closed");
    assert_eq!(steps[5]["alternatives"][1]["then"], "end");
    assert_eq!(
        steps[5]["alternatives"][1]["verdict"]["reason"],
        json!({"subject": "close", "expected": "1000", "observed": "1002", "upstream_grade": "WRONG CODE", "nested": [{"subject": "frame", "expected": null, "observed": null, "upstream_grade": null, "nested": []}]})
    );
    assert_eq!(steps[6]["otherwise"]["end"]["kind"], "informational");
    assert_eq!(steps[8]["duration_seconds"], 0.01);
    assert_eq!(
        steps[9]["alternatives"][0]["expected"]["pattern"],
        json!({"Reported": "x"})
    );
    assert_eq!(
        steps[10]["payloads"][0],
        json!({"frame": {"Filler": {"captured": "size", "offset": 1}}, "unencoded": "capture `size` was not set"})
    );
    assert_eq!(
        steps[11]["payloads"][0],
        json!({"frame": {"Line": "after"}, "unencoded": "follows a frame that was not encoded: capture `size` was not set"})
    );
    assert_eq!(steps[12]["split"], json!({"every": 3}));
    let fallback = &exported["cases"][1];
    assert_eq!(fallback["reference"], Json::Null);
    assert_eq!(
        fallback["origin"],
        json!({"kind": "upstream", "upstream": "Echo suite", "identifier": "9.1"})
    );
    assert_eq!(fallback["feature"], json!({"requires": "upper"}));
    assert_eq!(
        fallback["fallback"],
        json!({"reason": "reacts to each line as it arrives"})
    );
    assert!(fallback.get("steps").is_none());
}

#[test]
fn exports_captured_values() {
    assert_eq!(
        serde_json::to_value(Value::Integer(5)).unwrap(),
        json!({"integer": 5})
    );
    assert_eq!(
        serde_json::to_value(Value::Bytes(vec![0, 255])).unwrap(),
        json!({"bytes": "00ff"})
    );
}

#[test]
#[should_panic(expected = "`split` takes increasing offsets from 1, not [2, 1]")]
fn refuses_a_split_out_of_order() {
    let _ = Transmission::<Echo>::new().split([2, 1]);
}

#[test]
#[should_panic(expected = "`split_every` takes a size from 1, not 0")]
fn refuses_a_split_into_empty_pieces() {
    let _ = Transmission::<Echo>::new().split_every(0);
}

#[test]
#[should_panic(expected = "`split` takes increasing offsets from 1, not [0]")]
fn refuses_a_split_at_the_start() {
    let _ = Transmission::<Echo>::new().split([0]);
}
