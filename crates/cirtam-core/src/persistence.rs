use crate::circuit::Circuit;
use serde::{Deserialize, Serialize};

pub const CIRTAM_EXTENSION: &str = "crtm";
pub const CIRTAM_I_EXTENSION: &str = "crtmi";
pub const FORMAT_VERSION: u32 = 3;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: u32,
    circuit: Circuit,
}

#[derive(Deserialize)]
struct DocumentHeader {
    #[serde(default)]
    format: Option<serde_json::Value>,
    #[serde(default)]
    version: Option<serde_json::Value>,
}

pub fn encode(circuit: &Circuit) -> Result<String, String> {
    circuit.validate()?;
    serde_json::to_string_pretty(&Document {
        format: "cirtam".into(),
        version: FORMAT_VERSION,
        circuit: circuit.clone(),
    })
    .map_err(|error| error.to_string())
}

pub fn decode(text: &str) -> Result<Circuit, String> {
    decode_with_version(text).map(|(_, circuit)| circuit)
}

pub fn decode_with_version(text: &str) -> Result<(u32, Circuit), String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let header: DocumentHeader = serde_json::from_str(text).map_err(|error| error.to_string())?;
    match header.format.as_ref().and_then(serde_json::Value::as_str) {
        Some("cirtam") => {}
        Some("cirmat") => {
            return Err(
                "Legacy \"cirmat\" format is no longer supported. Expected format \"cirtam\" version 3."
                    .into(),
            );
        }
        _ => {
            return Err(
                "Unsupported or missing circuit file format. Expected format \"cirtam\" version 3."
                    .into(),
            );
        }
    }
    match header.version.as_ref() {
        Some(value) if value.as_u64() == Some(u64::from(FORMAT_VERSION)) && !value.is_f64() => {}
        Some(value) if matches!(value.as_u64(), Some(1 | 2)) && !value.is_f64() => {
            let version = value.as_u64().unwrap();
            return Err(format!(
                "Circuit file version {version} is no longer supported. Expected format \"cirtam\" version {FORMAT_VERSION}."
            ));
        }
        Some(value) if value.is_u64() && !value.is_f64() => {
            let version = value.as_u64().unwrap();
            return Err(format!(
                "Unsupported circuit file version {version}. Expected format \"cirtam\" version {FORMAT_VERSION}."
            ));
        }
        _ => {
            return Err(format!(
                "Unsupported or missing circuit file version. Expected format \"cirtam\" version {FORMAT_VERSION}."
            ));
        }
    }
    let document: Document = serde_json::from_str(text).map_err(|error| error.to_string())?;
    document.circuit.validate_geometry()?;
    Ok((document.version, document.circuit))
}
