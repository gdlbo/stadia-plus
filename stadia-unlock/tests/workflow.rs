use std::io::Cursor;

use stadia_unlock::build_payload;
use stadia_unlock::payload::Mode;
use stadia_unlock::transport::Transport;
use stadia_unlock::workflow::{run_device, write_payload, Outcome, PERMANENT_PROMPT};
use stadia_unlock::{Error, RT1060};

struct MockTransport {
    writes: Vec<Vec<u8>>,
    result: Result<usize, ()>,
}

impl MockTransport {
    fn ok() -> Self {
        Self {
            writes: Vec::new(),
            result: Ok(usize::MAX),
        }
    }

    fn short(count: usize) -> Self {
        Self {
            writes: Vec::new(),
            result: Ok(count),
        }
    }

    fn failing() -> Self {
        Self {
            writes: Vec::new(),
            result: Err(()),
        }
    }
}

impl Transport for MockTransport {
    fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        self.writes.push(data.to_vec());
        match self.result {
            Ok(usize::MAX) => Ok(data.len()),
            Ok(count) => Ok(count),
            Err(()) => Err(Error::Io(std::io::Error::other("mock write error"))),
        }
    }
}

fn run(mode: Mode, input: &str, transport: &mut MockTransport) -> (Outcome, String) {
    let payload = build_payload(&RT1060, mode).unwrap();
    let mut reader = Cursor::new(input.as_bytes());
    let mut output = Vec::new();
    let outcome = run_device(transport, &payload, mode, &mut reader, &mut output).unwrap();
    (outcome, String::from_utf8(output).unwrap())
}

#[test]
fn rom_patch_prints_payload_and_success() {
    let payload = build_payload(&RT1060, Mode::RomPatch).unwrap();
    let mut transport = MockTransport::ok();
    let (outcome, output) = run(Mode::RomPatch, "", &mut transport);

    assert_eq!(
        outcome,
        Outcome::Sent {
            written: payload.len()
        }
    );
    assert_eq!(transport.writes, vec![payload.bytes().to_vec()]);
    assert!(output.starts_with("Generated payload:\n20207230: "));
    assert!(output.contains("Writing payload...\n"));
    assert!(output.ends_with("Exploit succeeded! HAB is disabled for this boot\n"));
}

#[test]
fn rom_patch_reports_short_write() {
    let payload = build_payload(&RT1060, Mode::RomPatch).unwrap();
    let mut transport = MockTransport::short(payload.len() - 1);
    let (outcome, output) = run(Mode::RomPatch, "", &mut transport);

    assert_eq!(
        outcome,
        Outcome::Sent {
            written: payload.len() - 1
        }
    );
    assert!(output.ends_with(&format!("Exploit failed ({})\n", payload.len() - 1)));
}

#[test]
fn field_return_requires_exact_confirmation() {
    for input in ["", "\n", "reopen\n", "REOPEN \n"] {
        let mut transport = MockTransport::ok();
        let (outcome, output) = run(Mode::FieldReturn, input, &mut transport);
        assert_eq!(outcome, Outcome::Cancelled, "input={input:?}");
        assert!(transport.writes.is_empty(), "input={input:?}");
        assert!(output.starts_with(PERMANENT_PROMPT));
        assert!(output.ends_with("Cancelled. Nothing has been done.\n"));
    }
}

#[test]
fn field_return_accepts_reopen_with_lf_and_crlf() {
    for input in ["REOPEN\n", "REOPEN\r\n"] {
        let payload = build_payload(&RT1060, Mode::FieldReturn).unwrap();
        let mut transport = MockTransport::ok();
        let (outcome, output) = run(Mode::FieldReturn, input, &mut transport);

        assert_eq!(
            outcome,
            Outcome::Sent {
                written: payload.len()
            }
        );
        assert_eq!(transport.writes, vec![payload.bytes().to_vec()]);
        assert!(output.contains(
            "Exploit written. \"FR Blank RT Family\" USB product string means success.\n"
        ));
    }
}

#[test]
fn permanent_prompt_is_pinned_to_the_original_text() {
    assert_eq!(
        PERMANENT_PROMPT,
        "THIS ACTION IS IRREVERSIBLE. Type \"REOPEN\" (case-sensitive) to permanently\nreopen HAB on your device, or anything else to cancel: "
    );
}

#[test]
fn sdp_identifiers_match_reference() {
    use stadia_unlock::transport::{SDP_PID, SDP_VID};
    assert_eq!(SDP_VID, 0x1fc9);
    assert_eq!(SDP_PID, 0x0135);
}

#[test]
fn field_return_accepts_reopen_without_trailing_newline() {
    let payload = build_payload(&RT1060, Mode::FieldReturn).unwrap();
    let mut transport = MockTransport::ok();
    let (outcome, _) = run(Mode::FieldReturn, "REOPEN", &mut transport);
    assert_eq!(
        outcome,
        Outcome::Sent {
            written: payload.len()
        }
    );
}

#[test]
fn field_return_ignores_short_write_like_the_original() {
    let payload = build_payload(&RT1060, Mode::FieldReturn).unwrap();
    let mut transport = MockTransport::short(1);
    let (outcome, output) = run(Mode::FieldReturn, "REOPEN\n", &mut transport);
    assert_eq!(outcome, Outcome::Sent { written: 1 });
    assert!(output
        .contains("Exploit written. \"FR Blank RT Family\" USB product string means success.\n"));
    assert_eq!(transport.writes, vec![payload.bytes().to_vec()]);
}

#[test]
fn eof_prints_newline_before_cancel_message() {
    let mut transport = MockTransport::ok();
    let (outcome, output) = run(Mode::FieldReturn, "", &mut transport);
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(output.contains(&format!(
        "{PERMANENT_PROMPT}\nCancelled. Nothing has been done.\n"
    )));
}

#[test]
fn transport_error_propagates() {
    let payload = build_payload(&RT1060, Mode::RomPatch).unwrap();
    let mut transport = MockTransport::failing();
    let mut reader = Cursor::new(Vec::new());
    let mut output = Vec::new();
    let result = run_device(
        &mut transport,
        &payload,
        Mode::RomPatch,
        &mut reader,
        &mut output,
    );
    assert!(matches!(result, Err(Error::Io(_))));
}

#[test]
fn write_payload_uses_file_or_stdout() {
    let payload = build_payload(&RT1060, Mode::RomPatch).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("payload.bin");
    let mut stdout = Vec::new();
    write_payload(path.to_str().unwrap(), &payload, &mut stdout).unwrap();
    assert!(stdout.is_empty());
    assert_eq!(std::fs::read(path).unwrap(), payload.bytes());

    let mut stdout = Vec::new();
    write_payload("-", &payload, &mut stdout).unwrap();
    assert_eq!(stdout, payload.bytes());
}
