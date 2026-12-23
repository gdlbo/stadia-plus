//! Command line entry point for `stadia-unlock`.

use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;

use stadia_unlock::payload::{build_payload, Mode};
use stadia_unlock::transport::HidTransport;
use stadia_unlock::workflow::{run_device, write_payload};
use stadia_unlock::{Error, RT1060};

#[derive(Debug, Parser)]
#[command(
    name = "stadia-unlock",
    version,
    about = "Bypass NXP i.MX RT High-Assurance Boot via USB Serial Download Protocol buffer overrun"
)]
struct Cli {
    /// Write the HID exploit payload to FILE (or - for stdout) instead of running it on a device
    #[arg(short = 'w', long = "write-to-file", value_name = "FILE")]
    write_to_file: Option<String>,

    /// Permanently unlock by blowing the FIELD_RETURN eFuse instead of patching BootROM for one boot
    #[arg(long)]
    permanent: bool,
}

fn run(cli: Cli) -> Result<(), Error> {
    let mode = Mode::from_permanent(cli.permanent);
    let payload = build_payload(&RT1060, mode)?;

    if let Some(destination) = cli.write_to_file {
        let stdout = io::stdout();
        let mut stdout = stdout.lock();
        write_payload(&destination, &payload, &mut stdout)?;
    } else {
        let mut transport = HidTransport::open()?;
        let stdin = io::stdin();
        let mut input = stdin.lock();
        let stdout = io::stdout();
        let mut output = stdout.lock();
        run_device(&mut transport, &payload, mode, &mut input, &mut output)?;
    }

    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "error: {error}");
            ExitCode::FAILURE
        }
    }
}
