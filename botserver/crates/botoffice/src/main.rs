use botcontracts::roles::ExecutionRole;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match botroleengines::install()
        .and_then(|()| botscale_pg::worker::run_role_process(ExecutionRole::Office, &args))
    {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("botoffice: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
