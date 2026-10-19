use std::process::ExitCode;

use panthalassa::{app, cli};

fn main() -> ExitCode {
    let options = match cli::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("panthalassa: {e}\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    match app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("panthalassa: {e}");
            ExitCode::FAILURE
        }
    }
}
