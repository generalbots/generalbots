use botcontracts::roles::ExecutionRole;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match botscale::runtime::run_process(ExecutionRole::Integrations, &args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("botintegrationworker: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
