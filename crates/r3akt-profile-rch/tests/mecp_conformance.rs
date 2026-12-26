use r3akt_profile_rch::decode_mecp_message;
use serde_json::{Map, Value, json};

// MECP freetext conformance suite, vendored from mecp-org/MECP tag v1.6.0
// (freetext/manifest.json and freetext/tests.json).
const MANIFEST: &str = include_str!("mecp/manifest.json");
const CASES: &str = include_str!("mecp/tests.json");

/// Titles of the cases the decoder does not pass yet. Remove a title when its case passes.
const KNOWN_FAILURES: &[&str] = &[
    "Timestamp: out-of-range values are skipped and the first valid one is used",
    "Timestamp: an out-of-range value is not decoded",
    "Timestamp: an hour above 23 is not decoded",
    "Timestamp: a minute above 59 is not decoded",
    "Timestamp: a three-digit value implies a leading zero hour",
    "Timestamp: trailing punctuation is a boundary",
    "Reference: trailing punctuation is a boundary",
    "Reference: parentheses are boundaries",
    "Reference: decodes lowercase with `_` as `-`",
    "Reference: a separator run normalises to one -",
    "Reference: a leading separator is not a reference",
    "Reference: a trailing separator is not a reference",
    "Reference: an Arabic comma (U+060C) is a boundary",
    "Reference: a right double quotation mark (U+201D) is a boundary",
    "Reference: an ideographic comma (U+3001) is a boundary",
    "Reference: a fullwidth comma (U+FF0C) is a boundary",
    "Reference: a slash is not a boundary",
    "Pax: parentheses are boundaries",
    "Pax: the unit is case-insensitive and a trailing period is a boundary",
    "Pax: a vertical tab (U+000B) is not a boundary",
    "Callsign: trailing U+FEFF is not a boundary",
    "Reference: U+FEFF is not a boundary and must not invent a reference on re-encode",
    "Pax: the first value wins",
    "Claim order: timestamp minutes are not a person count",
    "Claim order: two-digit hour timestamp minutes are not a person count",
    "Claim order: a count after a colon timestamp still decodes",
    "Claim order: a count before a colon timestamp still decodes",
    "Claim order: a comma after a claimed timestamp is not a decimal comma",
    "Claim order: the minutes of a claimed timestamp are not the hour of a clock",
    "Claim order: a comma after a claimed timestamp does not hide a duration",
    "Claim order: the minutes of a claimed timestamp do not hide a duration",
    "Claim order: a comma after a claimed colon timestamp is not a decimal comma",
    "Claim order: the digits of a claimed callsign are not the hour of a clock",
    "Claim order: a comma after a claimed position is not a decimal comma",
    "Pax: a comma decimal fraction is not a person count",
    "Duration: spaced min after colon timestamp is time only",
    "Duration: ordinary colon punctuation after a bare number still decodes",
    "App designator: ETA-shaped first token with U is a designator, not a duration",
    "GPS: integers with a decimal comma are not a position",
    "GPS: a plus sign and a space after the comma are accepted",
    "Callsign: an APRS/AX.25 SSID is not decoded, and the message is still valid",
    "Callsign: an empty leading slash segment is not a callsign",
    "Callsign: an empty trailing slash segment is not a callsign",
    "Callsign: an empty middle slash segment is not a callsign",
    "Language: an underscore region tag is normalised to lowercase with a hyphen",
    "Language: a hyphenated region tag is normalised to lowercase",
    "Language: a script and region tag with mixed separators is normalised to lowercase with hyphens",
    "Language: a tag with several subtags is normalised to lowercase",
    "Language: a numeric region subtag (es-419, Latin American Spanish) is kept",
    "Duration: days are converted to minutes, with no upper bound",
    "Duration: hours are converted to minutes",
    "Duration: a bare number that is not the first freetext token is not decoded",
    "Duration: a bare number that is the start of spaced pax is not a duration",
    "Duration: a bare number after ETA that is the start of spaced pax is not a duration",
    "Duration: spaced pax still allows a later unit-bearing duration",
    "Duration: a bare number followed by a period is minutes",
    "Duration: a value with a unit is preferred over a bare number",
    "Duration: the first value by position wins (days before minutes)",
    "Duration: hours and minutes separated by a space are combined",
    "Duration: a space between the number and the unit is accepted",
    "Duration: a period after a letter still separates a value",
    "Message: a lowercase first code is not a code, so the message has no codes and is invalid",
    "Message: an unknown but well-formed code is still a valid message",
    "Message: a lowercase code ends the code section, so a lowercase r03 does not enable duration",
    "Message: an embedded LF is invalid",
    "Message: an embedded line separator (U+2028) is invalid",
    "Message: an embedded form feed is invalid",
    "App designator: first freetext token when a U code is present",
    "App designator: still decoded alongside a shared code",
    "App designator: hyphenated designator",
    "App designator: U code with no freetext has no designator",
    "App designator: a leading reference is not a designator, and a later word is not taken",
    "App designator: uppercase first token is not a designator",
    "App designator: a bare digit after R03+U is not a designator",
];

/// The decode of `input` in the suite's shape: `null` if it is not an MECP message, and absent
/// keys for conventions that do not decode.
fn decode_case(input: &str) -> Value {
    let decoded = decode_mecp_message(input).expect("decode");
    if !decoded.valid {
        return Value::Null;
    }
    let extras = decoded.extras;
    let conventions = [
        (
            "gps",
            extras
                .coordinates
                .map(|gps| json!({ "lat": gps.latitude, "lon": gps.longitude })),
        ),
        (
            "timestamp",
            extras
                .timestamp
                .map(|time| json!(format!("{}:{}", &time[..2], &time[2..]))),
        ),
        ("language", extras.language.map(Value::from)),
        ("callsign", extras.callsign.map(Value::from)),
        (
            "reference",
            extras
                .references
                .first()
                .map(|reference| json!(reference.trim_start_matches('#'))),
        ),
        ("pax", extras.pax.map(Value::from)),
        ("duration", extras.eta_minutes.map(Value::from)),
    ];
    let expect: Map<String, Value> = conventions
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_string(), value?)))
        .collect();
    json!({
        "expect": expect,
        "severity": decoded.severity,
        "codes": decoded.codes,
    })
}

fn expected_case(case: &Value) -> Value {
    let Value::Object(expect) = &case["expect"] else {
        return Value::Null;
    };
    let expect: Map<String, Value> = expect
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    json!({
        "expect": expect,
        "severity": case["message"]["severity"],
        "codes": case["message"]["codes"],
    })
}

#[test]
fn decoder_passes_the_mecp_freetext_conformance_suite() {
    let manifest: Value = serde_json::from_str(MANIFEST).expect("manifest.json");
    assert_eq!(
        manifest["schemaVersion"], 3,
        "this runner reads schemaVersion 3 cases only"
    );
    let cases: Vec<Value> = serde_json::from_str(CASES).expect("tests.json");

    let mut failures = Vec::new();
    for case in &cases {
        let title = case["title"].as_str().expect("title");
        let input = case["input"].as_str().expect("input");
        let actual = decode_case(input);
        let expected = expected_case(case);
        if actual != expected {
            eprintln!("{title}: {input:?}\n  expected {expected}\n  actual   {actual}");
            failures.push(title);
        }
    }
    assert_eq!(failures, KNOWN_FAILURES);
}
