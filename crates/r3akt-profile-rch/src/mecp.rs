//! MECP emergency messages in the shape of the RCH API. The shared `mecp` crate decodes them.
use mecp::CODEBOOK;
use serde::{Deserialize, Serialize};

use crate::RchProfileError;

const MECP_PREFIX: &str = "MECP/";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MecpCoordinates {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MecpDecodedExtras {
    /// App that defines the message's private-use `U` codes, when it names itself.
    pub app_designator: Option<String>,
    pub callsign: Option<String>,
    pub eta_minutes: Option<u64>,
    pub language: Option<String>,
    pub pax: Option<u64>,
    /// MECP reads one reference; it is a list because API clients expect one.
    pub references: Vec<String>,
    pub coordinates: Option<MecpCoordinates>,
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedMecpCode {
    pub code: String,
    pub category: String,
    pub label: String,
    pub known: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecodedMecpMessage {
    /// Severity and codes could be read. `warnings` says when the text is not strictly valid MECP.
    pub valid: bool,
    pub severity: Option<u8>,
    pub codes: Vec<String>,
    pub category: Option<String>,
    pub details: String,
    pub raw: String,
    pub byte_length: usize,
    pub code_details: Vec<DecodedMecpCode>,
    pub extras: MecpDecodedExtras,
    pub warnings: Vec<String>,
}

#[must_use]
pub fn mecp_category_label(category: &str) -> &str {
    match category {
        "U" => "Private Use",
        _ => category
            .parse()
            .ok()
            .and_then(|letter: char| CODEBOOK.categories.get(&letter))
            .map_or("MECP", |category| category.name.as_str()),
    }
}

#[must_use]
pub fn mecp_severity_label(severity: u8) -> &'static str {
    match severity {
        0 => "Mayday",
        1 => "Urgent",
        2 => "Safety",
        3 => "Routine",
        _ => "Unknown",
    }
}

#[must_use]
pub fn mecp_severity_status(severity: u8) -> &'static str {
    match severity {
        0 => "red",
        1 => "yellow",
        2 => "green",
        _ => "unknown",
    }
}

#[must_use]
pub fn mecp_event_label(code: &str) -> Option<&'static str> {
    CODEBOOK.codes.get(code).map(String::as_str)
}

fn invalid_mecp_message(raw: &str, warnings: Vec<String>) -> DecodedMecpMessage {
    DecodedMecpMessage {
        valid: false,
        severity: None,
        codes: Vec::new(),
        category: None,
        details: String::new(),
        raw: raw.to_string(),
        byte_length: raw.len(),
        code_details: Vec::new(),
        extras: MecpDecodedExtras::default(),
        warnings,
    }
}

/// The same text with its line breaks and spaces put right, so that wrong spacing (such as details
/// typed on several lines) does not hide a Mayday.
fn repair_spacing(raw: &str) -> Option<String> {
    let (prefix, rest) = raw.split_at_checked("MECP/0/".len())?;
    let words = rest.split_whitespace().collect::<Vec<_>>();
    Some(format!("{prefix}{}", words.join(" ")))
}

/// The decoder leaves such a position in the text; the operator should know that it is wrong.
fn out_of_range_position_warning(token: &str) -> Option<String> {
    let (latitude, longitude) = token.split_once(',')?;
    let latitude = latitude.parse::<f64>().ok()?;
    let longitude = longitude.parse::<f64>().ok()?;
    (latitude.abs() > 90.0 || longitude.abs() > 180.0)
        .then(|| format!("Coordinates outside valid range: \"{token}\"."))
}

/// Decode an MECP event body while preserving the original text payload.
pub fn decode_mecp_message(input: &str) -> Result<DecodedMecpMessage, RchProfileError> {
    let raw = input.trim();
    let mut warnings = Vec::new();
    let message = mecp::decode(input).or_else(|| {
        warnings.push("Not valid MECP: it has extra spaces or a line break.".to_string());
        mecp::decode(&repair_spacing(raw)?)
    });
    let Some(message) = message else {
        let warnings = if raw.starts_with(MECP_PREFIX) {
            vec!["Not an MECP message: the severity or the event code is wrong.".to_string()]
        } else {
            Vec::new()
        };
        return Ok(invalid_mecp_message(raw, warnings));
    };

    let code_details = message
        .codes
        .iter()
        .map(|code| {
            let label = mecp_event_label(code);
            DecodedMecpCode {
                code: code.clone(),
                category: code[..1].to_string(),
                label: label.unwrap_or(code).to_string(),
                known: label.is_some(),
            }
        })
        .collect::<Vec<_>>();
    warnings.extend(
        code_details
            .iter()
            // Private-use codes have no shared meaning, so a missing label is expected.
            .filter(|detail| !detail.known && detail.category != "U")
            .map(|detail| format!("Unknown MECP event code \"{}\".", detail.code)),
    );
    warnings.extend(
        message
            .freetext
            .split_whitespace()
            .filter_map(out_of_range_position_warning),
    );
    let details = raw["MECP/0/".len()..]
        .split_whitespace()
        .skip(message.codes.len())
        .collect::<Vec<_>>()
        .join(" ");
    let values = message.conventions;

    Ok(DecodedMecpMessage {
        valid: true,
        severity: Some(message.severity),
        category: code_details.first().map(|code| code.category.clone()),
        codes: message.codes,
        details,
        raw: raw.to_string(),
        byte_length: raw.len(),
        code_details,
        extras: MecpDecodedExtras {
            app_designator: values.app_designator,
            callsign: values.callsign,
            eta_minutes: values.duration,
            language: values.language,
            pax: values.pax,
            references: values
                .reference
                .map(|tag| format!("#{tag}"))
                .into_iter()
                .collect(),
            coordinates: values.gps.map(|gps| MecpCoordinates {
                latitude: gps.lat,
                longitude: gps.lon,
            }),
            timestamp: values.timestamp.map(|time| time.replace(':', "")),
        },
        warnings,
    })
}
