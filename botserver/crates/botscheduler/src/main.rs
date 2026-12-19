use botcontracts::roles::ExecutionRole;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match botscale_pg::worker::run_role_process(ExecutionRole::Scheduler, &args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("botscheduler: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
