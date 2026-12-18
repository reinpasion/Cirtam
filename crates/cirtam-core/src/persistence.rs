use crate::circuit::Circuit;
use serde::{Deserialize, Serialize};

pub const CIRTAM_EXTENSION: &str = "crtm";
pub const CIRTAM_I_EXTENSION: &str = "crtmi";

#[derive(Serialize, Deserialize)]
struct Document {
    format: String,
    version: u32,
    circuit: Circuit,
}

pub fn encode(circuit: &Circuit) -> Result<String, String> {
    circuit.validate()?;
    serde_json::to_string_pretty(&Document {
        format: "cirtam".into(),
        version: 2,
        circuit: circuit.clone(),
    })
    .map_err(|error| error.to_string())
}

pub fn decode(text: &str) -> Result<Circuit, String> {
    decode_with_version(text).map(|(_, circuit)| circuit)
}

pub fn decode_with_version(text: &str) -> Result<(u32, Circuit), String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let header: serde_json::Value =
        serde_json::from_str(text).map_err(|error| error.to_string())?;
    if !matches!(
        (header["format"].as_str(), header["version"].as_u64()),
        (Some("cirtam"), Some(2))
    ) {
        return Err(
            "Unsupported circuit file format or version. Expected format \"cirtam\" version 2."
                .into(),
        );
    }
    if header["circuit"].as_object().is_some_and(|circuit| {
        circuit
            .get("connections")
            .is_none_or(serde_json::Value::is_null)
    }) {
        return Err("Version 2 requires explicit connection records.".into());
    }
    let document: Document = serde_json::from_value(header).map_err(|error| error.to_string())?;
    document.circuit.validate_geometry()?;
    Ok((document.version, document.circuit))
}
