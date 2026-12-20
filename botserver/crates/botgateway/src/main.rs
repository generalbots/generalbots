use botcontracts::roles::ExecutionRole;

fn run(args: &[String]) -> Result<(), String> {
    let role = ExecutionRole::Gateway;
    botscale_pg::worker::run_http_role(role, args, || {
        let mut argv = vec![role.default_binary().to_owned()];
        argv.extend_from_slice(args);
        if !args.iter().any(|arg| arg == "--noconsole") {
            argv.push("--noconsole".into());
        }
        argv.push("--role=gateway".into());
        bothttp_runtime::run(argv).map_err(|error| error.to_string())
    })
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("botgateway: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
