use std::process::Command;

#[test]
fn process_prints_role_spec_and_rejects_foreign_role() {
    let bin = env!("CARGO_BIN_EXE_botrealtime");
    let help = Command::new(bin)
        .arg("--help")
        .output()
        .expect("spawn help");
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("realtime"));

    let spec = Command::new(bin)
        .arg("--print-role-spec")
        .output()
        .expect("spawn role spec");
    assert!(spec.status.success());
    let text = String::from_utf8_lossy(&spec.stdout);
    assert!(text.contains("\"role\":\"realtime\""), "spec was: {text}");
    assert!(text.contains("\"capabilities\""));

    let mismatch = Command::new(bin)
        .args(["--role", "definitely-not-this-role", "--print-role-spec"])
        .output()
        .expect("spawn mismatch");
    assert!(!mismatch.status.success());
}

#[test]
fn serves_all_three_surfaces_and_upgrades_websockets_without_a_queue() {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    struct Guard(std::process::Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let reservations = ["BOTUI_PORT", "BOTUI_CLOUD_PORT", "BOTUI_LOGIN_PORT"]
        .map(|key| (key, TcpListener::bind("127.0.0.1:0").unwrap()));
    let ports = reservations
        .each_ref()
        .map(|(_, socket)| socket.local_addr().unwrap().port());
    let mut command = Command::new(env!("CARGO_BIN_EXE_botrealtime"));
    for ((key, _), port) in reservations.into_iter().zip(ports) {
        command.env(key, port.to_string());
    }
    let mut child = Guard(
        command
            .env_remove("DATABASE_URL")
            .env_remove("BOTSERVER_DATABASE_URL")
            .env("BOTSERVER_URL", "http://127.0.0.1:1")
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut request = |port, path: &str, headers: &str| {
        let mut stream = loop {
            if let Ok(socket) = TcpStream::connect(("127.0.0.1", port)) {
                break socket;
            }
            assert!(
                child.0.try_wait().unwrap().is_none(),
                "realtime exited during boot"
            );
            assert!(Instant::now() < deadline, "no listener on {port}");
            std::thread::sleep(Duration::from_millis(25));
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\n{headers}\r\n"
        )
        .unwrap();
        let mut reader = std::io::BufReader::new(stream);
        let mut line = String::new();
        std::io::BufRead::read_line(&mut reader, &mut line).unwrap();
        line
    };
    for port in ports {
        // The deliberately unreachable API must make health fail closed.
        let status = request(port, "/health", "Connection: close\r\n");
        assert!(status.starts_with("HTTP/1.1 503"), "{port}: {status}");
    }
    let status = request(ports[0], "/ws/chat",
        "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n");
    assert!(status.starts_with("HTTP/1.1 101"), "{status}");
}
