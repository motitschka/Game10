use std::process::ExitCode;

use panthalassa::session::switch_update;
use panthalassa::{app, cli};

fn main() -> ExitCode {
    // First, while there is one thread.
    switch_update::register();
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
