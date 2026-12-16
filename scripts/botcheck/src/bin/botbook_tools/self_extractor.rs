//! Append a compressed stack payload to the desktop app binary.

use crate::sha256::Sha256;
use crate::util::{sorted_dir_entries, TempDir};
use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

const MAGIC: &[u8; 12] = b"GB7PAYLOAD!!";

fn has_zstd() -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        let candidate = dir.join("zstd");
        if candidate.is_file() {
            return Some(candidate);
        }
        let exe = dir.join("zstd.exe");
        if exe.is_file() {
            return Some(exe);
        }
    }
    None
}

fn octal_field(value: u64, width: usize, target: &mut [u8]) {
    let digits = width.saturating_sub(1);
    let text = format!("{value:0digits$o}");
    let bytes = text.as_bytes();
    let start = target.len().saturating_sub(width);
    let slice = &mut target[start..];
    for byte in slice.iter_mut() {
        *byte = 0;
    }
    if bytes.len() <= digits {
        let end = digits.min(slice.len());
        slice[..bytes.len()].copy_from_slice(bytes);
        if end < slice.len() {
            slice[end] = 0;
        }
    } else {
        let tail = &bytes[bytes.len() - digits..];
        slice[..digits].copy_from_slice(tail);
        slice[digits] = 0;
    }
}

fn write_header(file: &mut File, name: &[u8], mode: u32, size: u64, mtime: u64, typeflag: u8, linkname: &[u8]) -> Result<(), String> {
    let mut header = [0u8; 512];
    let name_len = name.len().min(100);
    header[..name_len].copy_from_slice(&name[..name_len]);
    octal_field(u64::from(mode & 0o7777), 8, &mut header[100..108]);
    octal_field(0, 8, &mut header[108..116]);
    octal_field(0, 8, &mut header[116..124]);
    octal_field(size, 12, &mut header[124..136]);
    octal_field(mtime, 12, &mut header[136..148]);
    for byte in &mut header[148..156] {
        *byte = b' ';
    }
    header[156] = typeflag;
    let link_len = linkname.len().min(100);
    header[157..157 + link_len].copy_from_slice(&linkname[..link_len]);
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    header[265..270].copy_from_slice(b"ustar");
    header[297..302].copy_from_slice(b"ustar");
    octal_field(0, 8, &mut header[329..337]);
    octal_field(0, 8, &mut header[337..345]);
    let checksum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
    let checksum_text = format!("{checksum:06o}\0 ");
    header[148..156].copy_from_slice(checksum_text.as_bytes());
    file.write_all(&header).map_err(|error| error.to_string())
}

fn pax_record(key: &str, value: &str) -> Vec<u8> {
    let body = format!(" {key}={value}\n");
    let body_bytes = body.as_bytes();
    let mut length = body_bytes.len() + 1;
    loop {
        let digits = length.to_string().len();
        let total = body_bytes.len() + digits;
        if total == length {
            break;
        }
        length = total;
    }
    format!("{length}{body}").into_bytes()
}

fn write_pax(file: &mut File, name: &str, linkname: &str, mode: u32, mtime: u64) -> Result<(), String> {
    let mut payload = Vec::new();
    if name.len() > 100 {
        payload.extend_from_slice(&pax_record("path", name));
    }
    if linkname.len() > 100 {
        payload.extend_from_slice(&pax_record("linkpath", linkname));
    }
    if payload.is_empty() {
        return Ok(());
    }
    let header_name = b"PaxHeader";
    write_header(
        file,
        header_name,
        0o644,
        payload.len() as u64,
        mtime,
        b'x',
        b"",
    )?;
    file.write_all(&payload).map_err(|error| error.to_string())?;
    let padding = (512 - (payload.len() % 512)) % 512;
    if padding > 0 {
        let zeros = [0u8; 512];
        file.write_all(&zeros[..padding])
            .map_err(|error| error.to_string())?;
    }
    let _ = mode;
    Ok(())
}

fn add_entry(file: &mut File, path: &Path, arcname: &str) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mode = {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            metadata.permissions().mode()
        }
        #[cfg(not(unix))]
        {
            if metadata.is_dir() { 0o755 } else { 0o644 }
        }
    };
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_secs());
    let file_type = metadata.file_type();
    if file_type.is_symlink() {
        let target = fs::read_link(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let linkname = target.to_string_lossy().into_owned();
        write_pax(file, arcname, &linkname, mode, mtime)?;
        write_header(
            file,
            arcname.as_bytes(),
            mode,
            0,
            mtime,
            b'2',
            linkname.as_bytes(),
        )?;
        return Ok(());
    }
    if metadata.is_dir() {
        let name = if arcname.ends_with('/') {
            arcname.to_owned()
        } else {
            format!("{arcname}/")
        };
        write_pax(file, &name, "", mode, mtime)?;
        write_header(file, name.as_bytes(), mode, 0, mtime, b'5', b"")?;
        for child in sorted_dir_entries(path)? {
            let Some(file_name) = child.file_name() else {
                continue;
            };
            let child_arc = format!("{name}{}", file_name.to_string_lossy());
            add_entry(file, &child, &child_arc)?;
        }
        return Ok(());
    }
    if metadata.is_file() {
        let size = metadata.len();
        write_pax(file, arcname, "", mode, mtime)?;
        write_header(file, arcname.as_bytes(), mode, size, mtime, b'0', b"")?;
        let mut source = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut buffer = [0u8; 64 * 1024];
        let mut written = 0u64;
        loop {
            let read = source.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read]).map_err(|error| error.to_string())?;
            written += read as u64;
        }
        if written != size {
            return Err(format!("{} changed while archiving", path.display()));
        }
        let padding = (512 - (size % 512)) % 512;
        if padding > 0 {
            let zeros = [0u8; 512];
            file.write_all(&zeros[..padding as usize])
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn build_archive(payload_dir: &Path, archive: &Path, level: i32) -> Result<(), String> {
    let temp = TempDir::new("gb7-payload-")?;
    let tar_path = temp.path().join("payload.tar");
    {
        let mut file = File::create(&tar_path).map_err(|error| error.to_string())?;
        for entry in sorted_dir_entries(payload_dir)? {
            let Some(name) = entry.file_name() else {
                continue;
            };
            let arcname = name.to_string_lossy().into_owned();
            add_entry(&mut file, &entry, &arcname)?;
        }
        let zeros = [0u8; 1024];
        file.write_all(&zeros).map_err(|error| error.to_string())?;
        file.flush().map_err(|error| error.to_string())?;
    }
    let Some(zstd) = has_zstd() else {
        return Err(
            "the zstd CLI is required (apt install zstd) to build the payload".to_owned(),
        );
    };
    let status = Command::new(zstd)
        .arg(format!("-{level}"))
        .arg("--force")
        .arg("--quiet")
        .arg("-o")
        .arg(archive)
        .arg(&tar_path)
        .status()
        .map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!("zstd failed ({status})"));
    }
    Ok(())
}

struct Options {
    app: PathBuf,
    payload: PathBuf,
    out: PathBuf,
    level: i32,
}

fn next_value(
    args: &[String],
    index: &mut usize,
    inline: Option<&str>,
    name: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_owned());
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("argument {name}: expected one argument"))
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut app: Option<PathBuf> = None;
    let mut payload: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut level = 19i32;
    let mut index = 0;
    while index < args.len() {
        let (name, inline) = match args[index].split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (args[index].clone(), None),
        };
        let inline_ref = inline.as_deref();
        match name.as_str() {
            "--app" => app = Some(PathBuf::from(next_value(args, &mut index, inline_ref, &name)?)),
            "--payload" => {
                payload = Some(PathBuf::from(next_value(args, &mut index, inline_ref, &name)?))
            }
            "--out" => out = Some(PathBuf::from(next_value(args, &mut index, inline_ref, &name)?)),
            "--level" => {
                let value = next_value(args, &mut index, inline_ref, &name)?;
                level = value.parse::<i32>().map_err(|_| {
                    format!(
                        "argument --level: invalid int value: {}",
                        crate::json::py_repr_str(&value)
                    )
                })?;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    let app = app.ok_or_else(|| "the following arguments are required: --app".to_owned())?;
    let payload = payload
        .ok_or_else(|| "the following arguments are required: --payload".to_owned())?;
    let out = out.ok_or_else(|| "the following arguments are required: --out".to_owned())?;
    Ok(Options {
        app,
        payload,
        out,
        level,
    })
}

fn copy_stream(
    input: &mut File,
    output: &mut File,
    outer: &mut Sha256,
    digest: Option<&mut Sha256>,
) -> Result<(), String> {
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut digest = digest;
    loop {
        let read = input.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        let chunk = &buffer[..read];
        outer.update(chunk);
        if let Some(hasher) = digest.as_deref_mut() {
            hasher.update(chunk);
        }
        output.write_all(chunk).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn set_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

pub fn run(args: &[String]) -> i32 {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    if !options.app.is_file() {
        eprintln!("missing app binary: {}", options.app.display());
        return 1;
    }
    if !options.payload.is_dir() {
        eprintln!(
            "missing payload directory: {}",
            options.payload.display()
        );
        return 1;
    }
    let temp = match TempDir::new("gb7-build-") {
        Ok(temp) => temp,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let archive = temp.path().join("payload.tar.zst");
    if let Err(error) = build_archive(&options.payload, &archive, options.level) {
        eprintln!("{error}");
        return 1;
    }
    let offset = match options.app.metadata() {
        Ok(metadata) => metadata.len(),
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let length = match archive.metadata() {
        Ok(metadata) => metadata.len(),
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    if let Some(parent) = options.out.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!("{error}");
                return 1;
            }
        }
    }
    let mut outer = Sha256::new();
    let mut digest = Sha256::new();
    let result = (|| -> Result<(), String> {
        let mut output = File::create(&options.out).map_err(|error| error.to_string())?;
        let mut app_file = File::open(&options.app).map_err(|error| error.to_string())?;
        copy_stream(&mut app_file, &mut output, &mut outer, None)?;
        let mut payload_file = File::open(&archive).map_err(|error| error.to_string())?;
        copy_stream(
            &mut payload_file,
            &mut output,
            &mut outer,
            Some(&mut digest),
        )?;
        let mut trailer = Vec::with_capacity(12 + 8 + 8 + 32);
        trailer.extend_from_slice(MAGIC);
        trailer.extend_from_slice(&offset.to_le_bytes());
        trailer.extend_from_slice(&length.to_le_bytes());
        let archive_digest = digest.finalize();
        trailer.extend_from_slice(&archive_digest);
        outer.update(&trailer);
        output.write_all(&trailer).map_err(|error| error.to_string())?;
        output.flush().map_err(|error| error.to_string())?;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("{error}");
        return 1;
    }
    if let Err(error) = set_executable(&options.out) {
        eprintln!("{error}");
        return 1;
    }
    let out_size = options.out.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    println!(
        "built {} ({out_size} bytes; app {offset} + payload {length})",
        options.out.display()
    );
    let digest = outer.finalize();
    println!("sha256 {}", Sha256::hex(&digest));
    0
}
