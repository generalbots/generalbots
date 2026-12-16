//! Loopback static asset server for BotApp's Tauri development hook.

#[path = "dev_static_server/http.rs"]
mod http;

use std::env;
use std::ffi::OsString;
use std::io::{self, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const USAGE: &str = "Usage: dev-static-server [--host LOOPBACK] [--port PORT] [--directory PATH]";
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);

struct Config {
    address: SocketAddr,
    root: PathBuf,
}

impl Config {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut host = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let mut port = 3000;
        let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../botui/ui");
        while let Some(option) = args.next() {
            let option = option.to_string_lossy();
            let (option, inline) = match option.split_once('=') {
                Some((option, value)) => (option, Some(OsString::from(value))),
                None => (option.as_ref(), None),
            };
            if matches!(option, "--help" | "-h") {
                return Ok(None);
            }
            let value = inline
                .or_else(|| args.next())
                .ok_or_else(|| format!("{option} requires a value"))?;
            match option {
                "--host" => host = parse_host(&value.to_string_lossy())?,
                "--port" => {
                    port = value
                        .to_string_lossy()
                        .parse()
                        .map_err(|_| format!("invalid port {value:?}"))?;
                }
                "--directory" => root = value.into(),
                _ => return Err(format!("unknown option {option}")),
            }
        }
        Ok(Some(Self {
            address: SocketAddr::new(host, port),
            root,
        }))
    }
}

fn parse_host(host: &str) -> Result<IpAddr, String> {
    if host == "localhost" {
        return Ok(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
    host.parse::<IpAddr>()
        .ok()
        .filter(IpAddr::is_loopback)
        .ok_or_else(|| format!("refusing non-loopback host {host:?}"))
}

fn handle_connection(mut stream: TcpStream, root: &std::path::Path) -> io::Result<()> {
    stream.set_read_timeout(Some(CONNECTION_TIMEOUT))?;
    stream.set_write_timeout(Some(CONNECTION_TIMEOUT))?;
    match http::Request::read(BufReader::new(&stream)) {
        Ok(Some(request)) => http::serve(&mut stream, root, request),
        Ok(None) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => http::bad_request(&mut stream),
        Err(error) => Err(error),
    }
}

fn run(config: Config) -> Result<(), (u8, String)> {
    let root = config
        .root
        .canonicalize()
        .ok()
        .filter(|root| root.is_dir())
        .ok_or_else(|| (2, format!("directory not found: {}", config.root.display())))?;
    let root = Arc::new(root);
    let listener = TcpListener::bind(config.address)
        .map_err(|error| (1, format!("cannot bind {}: {error}", config.address)))?;
    let address = listener
        .local_addr()
        .map_err(|error| (1, error.to_string()))?;
    println!(
        "dev-static-server: serving {} at http://{address}",
        root.display()
    );
    io::stdout()
        .flush()
        .map_err(|error| (1, error.to_string()))?;

    for incoming in listener.incoming() {
        let stream = incoming.map_err(|error| (1, format!("cannot accept connection: {error}")))?;
        let root = Arc::clone(&root);
        let _handler = thread::Builder::new()
            .spawn(move || {
                // A client can disconnect while an asset is being loaded.
                let _ = handle_connection(stream, &root);
            })
            .map_err(|error| (1, format!("cannot start connection handler: {error}")))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let result = match Config::parse(env::args_os().skip(1)) {
        Ok(Some(config)) => run(config),
        Ok(None) => {
            println!("{USAGE}");
            Ok(())
        }
        Err(error) => Err((2, format!("{error}\n{USAGE}"))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, error)) => {
            eprintln!("dev-static-server: {error}");
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_addresses_are_allowed() {
        for host in ["localhost", "127.0.0.1", "127.1.2.3", "::1"] {
            assert!(parse_host(host).is_ok(), "{host}");
        }
        for host in ["0.0.0.0", "::", "192.0.2.1", "example.test"] {
            assert!(parse_host(host).is_err(), "{host}");
        }
    }

    #[test]
    fn cli_supports_override_options() -> Result<(), String> {
        let args = ["--host=::1", "--port", "4100", "--directory", "ui space"];
        let config =
            Config::parse(args.into_iter().map(OsString::from))?.ok_or("expected configuration")?;
        assert_eq!(config.address.to_string(), "[::1]:4100");
        assert_eq!(config.root, PathBuf::from("ui space"));
        Ok(())
    }

    #[test]
    fn reports_when_the_port_is_already_in_use() -> io::Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let config = Config {
            address: listener.local_addr()?,
            root: env::temp_dir(),
        };
        assert!(matches!(run(config), Err((1, message)) if message.starts_with("cannot bind")));
        Ok(())
    }
}
