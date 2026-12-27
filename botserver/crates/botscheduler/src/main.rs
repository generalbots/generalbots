use botcontracts::roles::ExecutionRole;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(index) = args.iter().position(|arg| arg == "--sheet-report") {
        if args.get(index + 1).is_none() {
            eprintln!("botscheduler: --sheet-report requires a JSON payload or @fixture.json");
            return std::process::ExitCode::from(2);
        }
    }
    match botscale_pg::worker::run_scheduled_report_cli(&args) {
        Ok(Some(output)) => {
            println!("{output}");
            std::process::ExitCode::SUCCESS
        }
        Ok(None) => match botscale_pg::worker::run_role_process(ExecutionRole::Scheduler, &args) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("botscheduler: {error}");
                std::process::ExitCode::from(2)
            }
        },
        Err(error) => {
            eprintln!("botscheduler: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
