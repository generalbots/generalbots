use super::*;
use std::env;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    directory: PathBuf,
    root: PathBuf,
}

impl Fixture {
    fn new() -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let directory = env::temp_dir().join(format!(
            "botapp-static-server-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&directory)?;
        let fixture = Self {
            root: directory.join("www"),
            directory,
        };
        fs::create_dir_all(fixture.root.join("suite"))?;
        fs::write(fixture.root.join("suite/index.html"), "<h1>BotSuite</h1>")?;
        fs::write(fixture.root.join("suite/my app.mjs"), "export default 1;")?;
        fs::write(
            fixture.directory.join("outside.txt"),
            "outside the static root",
        )?;
        Ok(fixture)
    }

    fn request(&self, method: &str, target: &str) -> io::Result<String> {
        let input = format!("{method} {target} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let request = Request::read(input.as_bytes())?.ok_or_else(invalid_request)?;
        let mut output = Vec::new();
        serve(&mut output, &self.root.canonicalize()?, request)?;
        String::from_utf8(output).map_err(io::Error::other)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn serves_assets_with_mime_type_and_supports_head() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let get = fixture.request("GET", "/suite/my%20app.mjs?v=1")?;
    assert!(get.starts_with("HTTP/1.0 200 OK\r\n"));
    assert!(get.contains("\r\nContent-Type: text/javascript; charset=utf-8\r\n"));
    assert!(get.ends_with("\r\n\r\nexport default 1;"));

    let head = fixture.request("HEAD", "/suite/my%20app.mjs")?;
    assert!(head.starts_with("HTTP/1.0 200 OK\r\n"));
    assert!(head.contains("\r\nContent-Length: 17\r\n"));
    assert!(head.ends_with("\r\n\r\n"));
    Ok(())
}

#[test]
fn redirects_to_directory_index_and_lists_unindexed_directories() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let redirect = fixture.request("GET", "/suite?v=1")?;
    assert!(redirect.starts_with("HTTP/1.0 301 Moved Permanently\r\n"));
    assert!(redirect.contains("\r\nLocation: /suite/?v=1\r\n"));
    assert!(fixture
        .request("GET", "/suite/")?
        .ends_with("<h1>BotSuite</h1>"));

    fs::write(fixture.root.join("A & B.txt"), "")?;
    let listing = fixture.request("GET", "/")?;
    assert!(listing.contains("<a href=\"suite/\">suite/</a>"));
    assert!(listing.contains("<a href=\"A%20%26%20B.txt\">A &amp; B.txt</a>"));
    Ok(())
}

#[test]
fn rejects_escaping_and_malformed_targets() -> io::Result<()> {
    let fixture = Fixture::new()?;
    for target in [
        "/../outside.txt",
        "/%2e%2e/outside.txt",
        "/%2E%2E%2Foutside.txt",
        "/..%5Coutside.txt",
        "/bad%00name",
        "/outside%3a%3a$DATA",
        "/bad%Q3",
        "//other.example/suite",
    ] {
        assert!(
            fixture
                .request("GET", target)?
                .starts_with("HTTP/1.0 400 Bad Request\r\n"),
            "{target}"
        );
    }
    assert!(fixture.request("HEAD", "/missing")?.ends_with("\r\n\r\n"));
    assert!(fixture
        .request("GET", "/missing")?
        .starts_with("HTTP/1.0 404 Not Found\r\n"));
    assert!(fixture
        .request("POST", "/suite/")?
        .starts_with("HTTP/1.0 405 Method Not Allowed\r\n"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_expose_files_outside_the_static_root() -> io::Result<()> {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new()?;
    symlink("../outside.txt", fixture.root.join("outside-link.txt"))?;
    symlink("../../outside.txt", fixture.root.join("suite/index.htm"))?;
    fs::remove_file(fixture.root.join("suite/index.html"))?;
    fs::write(fixture.root.join("inside.html"), "inside the static root")?;
    symlink("inside.html", fixture.root.join("inside-link.html"))?;

    let escaped_file = fixture.request("GET", "/outside-link.txt")?;
    assert!(escaped_file.starts_with("HTTP/1.0 404 Not Found\r\n"));
    let listing = fixture.request("GET", "/suite/")?;
    assert!(!listing.contains("outside the static root"));
    assert!(!listing.contains("index.htm"));
    let internal_link = fixture.request("GET", "/inside-link.html")?;
    assert!(internal_link.ends_with("inside the static root"));
    let root_listing = fixture.request("GET", "/")?;
    assert!(!root_listing.contains("outside-link.txt"));
    Ok(())
}

#[test]
fn caps_request_headers() {
    let headers = "x".repeat(MAX_REQUEST_BYTES as usize);
    let input = format!("GET / HTTP/1.1\r\nX-Large: {headers}\r\n\r\n");
    assert!(Request::read(input.as_bytes()).is_err());
}
