//! Command workflows with injectable input, output and transport.

use std::io::{BufRead, Write};

use crate::error::Error;
use crate::payload::{Mode, Payload};
use crate::transport::Transport;

/// Confirmation text for the irreversible field-return mode.
pub const PERMANENT_PROMPT: &str = "THIS ACTION IS IRREVERSIBLE. Type \"REOPEN\" (case-sensitive) to permanently\nreopen HAB on your device, or anything else to cancel: ";

/// Result of an interactive run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The operator cancelled the irreversible operation.
    Cancelled,
    /// The tool sent the payload to the device.
    Sent {
        /// Number of bytes reported by the transport.
        written: usize,
    },
}

/// Write the payload to a file, or to standard output when `destination` is `-`.
pub fn write_payload(
    destination: &str,
    payload: &Payload,
    stdout: &mut dyn Write,
) -> Result<(), Error> {
    if destination == "-" {
        stdout.write_all(payload.bytes())?;
        stdout.flush()?;
    } else {
        std::fs::write(destination, payload.bytes())?;
    }
    Ok(())
}

fn confirm_permanent(input: &mut dyn BufRead, output: &mut dyn Write) -> Result<bool, Error> {
    output.write_all(PERMANENT_PROMPT.as_bytes())?;
    output.flush()?;

    let mut line = String::new();
    let count = input.read_line(&mut line)?;
    if count == 0 {
        output.write_all(b"\n")?;
        return Ok(false);
    }

    let line = line.strip_suffix('\n').unwrap_or(&line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    Ok(line == "REOPEN")
}

/// Send the payload to the device and print the operator messages.
pub fn run_device(
    transport: &mut dyn Transport,
    payload: &Payload,
    mode: Mode,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> Result<Outcome, Error> {
    if mode == Mode::FieldReturn && !confirm_permanent(input, output)? {
        writeln!(output, "Cancelled. Nothing has been done.")?;
        output.flush()?;
        return Ok(Outcome::Cancelled);
    }

    writeln!(output, "Generated payload:")?;
    output.write_all(payload.dump().as_bytes())?;
    writeln!(output, "Writing payload...")?;
    output.flush()?;

    let written = transport.write(payload.bytes())?;

    match mode {
        Mode::FieldReturn => {
            writeln!(
                output,
                "Exploit written. \"FR Blank RT Family\" USB product string means success."
            )?;
        }
        Mode::RomPatch => {
            if written != payload.len() {
                writeln!(output, "Exploit failed ({written})")?;
            } else {
                writeln!(output, "Exploit succeeded! HAB is disabled for this boot")?;
            }
        }
    }
    output.flush()?;

    Ok(Outcome::Sent { written })
}
