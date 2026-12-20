use botcontracts::roles::ExecutionRole;

fn install_host_engine() -> Result<(), String> {
    botscale_pg::worker::install_job_executor(Box::new(|_role, _job, payload, pool| {
        botvibe::vm_host_ops::execute_host_command(pool, payload)
    }))
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match install_host_engine()
        .and_then(|()| botscale_pg::worker::run_role_process(ExecutionRole::VibeHost, &args))
    {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("botvibe-host: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
