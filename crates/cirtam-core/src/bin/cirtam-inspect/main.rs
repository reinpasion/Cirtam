mod mcp;

use cirtam_core::diagnostics::{Diagnostic, Location, Severity};
use cirtam_core::{persistence, solver};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Usage: cirtam-inspect <file.crtm> | --mcp\n\
Inspects electrical nets, diagnostics, and DC operating-point readings only (transient analysis is not supported in cirtam-inspect).";

fn inspect(path: &Path) -> Result<Value, String> {
    let error = |message: &str| format!("{}: {message}", path.display());
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(persistence::CIRTAM_EXTENSION))
    {
        return Err(error("Expected a .crtm file."));
    }
    if !fs::metadata(path)
        .map_err(|e| error(&e.to_string()))?
        .is_file()
    {
        return Err(error("Expected a regular file."));
    }
    let text = fs::read_to_string(path).map_err(|e| error(&e.to_string()))?;
    let (format_version, circuit) =
        persistence::decode_with_version(&text).map_err(|message| error(&message))?;
    let connections = &circuit.connections;
    let nets: Vec<_> = solver::electrical_nets(&circuit)
        .map_err(|message| error(&message))?
        .into_iter()
        .map(|net| {
            let mut node_ids = BTreeSet::new();
            let terminals: Vec<_> = net
                .terminals
                .into_iter()
                .map(|(component, terminal)| {
                    node_ids.insert(connections.terminals[component][terminal]);
                    let label = &circuit.components[component].label;
                    let mut entry = json!({"component_index": component, "terminal": terminal + 1});
                    if !label.is_empty() {
                        entry["label"] = json!(label);
                    }
                    entry
                })
                .collect();
            for &wire in &net.wires {
                node_ids.extend(connections.wires[wire]);
            }
            json!({"node_ids": node_ids, "terminals": terminals, "wire_indices": net.wires})
        })
        .collect();
    let (dc_readings, diagnostics) = match solver::solve(&circuit) {
        Ok(solution) => {
            let readings: Vec<_> = solution
                .readings
                .iter()
                .enumerate()
                .map(|(component, reading)| {
                    let mut entry = json!({
                        "component_index": component,
                        "voltage_volts": reading.voltage,
                        "current_amps": reading.current,
                        "power_watts": reading.power().filter(|power| power.is_finite())
                    });
                    if let Some(energy) = reading.inductor_energy {
                        entry["stored_energy_joules"] = json!(energy.is_finite().then_some(energy));
                    }
                    if let Some(winding_power) = reading.inductor_winding_power {
                        entry["winding_power_watts"] =
                            json!(winding_power.is_finite().then_some(winding_power));
                    }
                    entry
                })
                .collect();
            (json!(readings), solution.diagnostics)
        }
        Err(diagnostics) => (Value::Null, diagnostics),
    };
    let diagnostics: Vec<_> = diagnostics.iter().map(diagnostic_json).collect();
    Ok(json!({
        "analysis": "dc_operating_point",
        "format_version": format_version,
        "wire_segments": circuit.wires.len(),
        "nets": nets,
        "diagnostics": diagnostics,
        "dc_readings": dc_readings
    }))
}

fn diagnostic_json(diagnostic: &Diagnostic) -> Value {
    let severity = match diagnostic.severity {
        Severity::Warning => "warning",
        Severity::Serious => "serious",
    };
    let location = match diagnostic.location {
        Some(Location::Component(index)) => json!({"kind": "component", "index": index}),
        Some(Location::Wire(index)) => json!({"kind": "wire", "index": index}),
        None => Value::Null,
    };
    json!({"severity": severity, "location": location, "message": diagnostic.message})
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [arg] if arg == "--mcp" => mcp::serve().map_err(|error| error.to_string()),
        [arg] if arg == "--help" || arg == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        [path] if !path.to_string_lossy().starts_with("--") => {
            inspect(Path::new(path)).map(|report| println!("{report:#}"))
        }
        _ => Err(USAGE.into()),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
