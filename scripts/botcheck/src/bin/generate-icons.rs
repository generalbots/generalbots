use image::{imageops::FilterType, ImageFormat, RgbaImage};
use regex::Regex;
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
const ICNS: [(u32, &[u8; 4]); 6] = [
    (16, b"icp4"),
    (32, b"icp5"),
    (64, b"icp6"),
    (128, b"ic07"),
    (256, b"ic08"),
    (512, b"ic09"),
];

#[derive(Clone)]
struct App {
    color: String,
    icon: String,
}
struct Row {
    id: String,
    route: String,
}

fn parse_args() -> Result<(PathBuf, Option<PathBuf>, Option<PathBuf>, bool), String> {
    let mut root = PathBuf::from(".");
    let (mut out, mut catalog, mut validate_only) = (None, None, false);
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = args.next().ok_or("--root requires a path")?.into(),
            "--out" => out = Some(args.next().ok_or("--out requires a path")?.into()),
            "--catalog" => catalog = Some(args.next().ok_or("--catalog requires a path")?.into()),
            "--validate-only" => validate_only = true,
            "--help" | "-h" => return Err("usage: generate-icons [--root PATH] [--catalog PATH] [--validate-only] [--out PATH]".into()),
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    let root = root
        .canonicalize()
        .map_err(|e| format!("could not resolve root: {e}"))?;
    let catalog = catalog.or_else(|| Some(root.join("desktop/linux/apps.tsv")));
    Ok((root, out, catalog, validate_only))
}

fn read_inputs(root: &Path, catalog: &Path) -> Result<(HashMap<String, App>, Vec<Row>), String> {
    let source = fs::read_to_string(root.join("botui/ui/suite/js/window-manager/01_registry.js"))
        .map_err(|e| format!("could not read app registry: {e}"))?;
    let re = Regex::new(r#"id:\s*"([^"]+)".*?color:\s*"([^"]+)".*?icon:\s*'([^']*)'"#)
        .map_err(|e| format!("invalid registry pattern: {e}"))?;
    let mut apps = HashMap::new();
    for line in source.lines() {
        if let Some(c) = re.captures(line) {
            let id = c[1].to_owned();
            if apps
                .insert(
                    id.clone(),
                    App {
                        color: c[2].to_owned(),
                        icon: c[3].trim().to_owned(),
                    },
                )
                .is_some()
            {
                return Err(format!("duplicate registry app id: {id}"));
            }
        }
    }
    if apps.is_empty() {
        return Err("registry parse found no apps".into());
    }
    let text = fs::read_to_string(catalog)
        .map_err(|e| format!("missing desktop app catalog {}: {e}", catalog.display()))?;
    let mut seen = std::collections::HashSet::new();
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if index == 0 || line.is_empty() {
            continue;
        }
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 4 {
            return Err(format!("malformed app row: {line:?}"));
        }
        let (id, route) = (fields[0].to_owned(), fields[2].to_owned());
        if !seen.insert(id.clone()) {
            return Err(format!("duplicate desktop app id: {id}"));
        }
        let app = apps
            .get(&id)
            .ok_or_else(|| format!("desktop app {id} is not in the registry"))?;
        if app.icon.is_empty() {
            return Err(format!("missing icon for {id}"));
        }
        let route = route
            .split('?')
            .next()
            .unwrap_or(&route)
            .trim_start_matches('/');
        let target = root.join("botui/ui").join(route);
        if !target.is_file() {
            return Err(format!("missing route for {id}: {}", fields[2]));
        }
        rows.push(Row {
            id,
            route: fields[2].to_owned(),
        });
    }
    Ok((apps, rows))
}

fn png_bytes(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}
fn write_ico(path: &Path, images: &[(u32, Vec<u8>)]) -> Result<(), String> {
    let mut data = Vec::new();
    data.extend(0u16.to_le_bytes());
    data.extend(1u16.to_le_bytes());
    data.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + images.len() * 16;
    for (size, png) in images {
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        data.extend([dim, dim, 0, 0]);
        data.extend(1u16.to_le_bytes());
        data.extend(32u16.to_le_bytes());
        data.extend((png.len() as u32).to_le_bytes());
        data.extend((offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in images {
        data.extend(png);
    }
    fs::write(path, data).map_err(|e| e.to_string())
}
fn write_icns(path: &Path, images: &[(&[u8; 4], Vec<u8>)]) -> Result<(), String> {
    let mut body = Vec::new();
    for (kind, png) in images {
        body.extend_from_slice(*kind);
        body.extend(((png.len() + 8) as u32).to_be_bytes());
        body.extend(png);
    }
    let mut data = b"icns".to_vec();
    data.extend(((body.len() + 8) as u32).to_be_bytes());
    data.extend(body);
    fs::write(path, data).map_err(|e| e.to_string())
}
fn color(value: &str) -> [u8; 3] {
    let mut text = value.trim().trim_start_matches('#').to_owned();
    if text.len() == 3 {
        text = text.chars().flat_map(|c| [c, c]).collect();
    }
    if text.len() != 6 {
        return [100, 116, 139];
    }
    let mut out = [100, 116, 139];
    for (i, slot) in out.iter_mut().enumerate() {
        if let Ok(v) = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16) {
            *slot = v;
        } else {
            return [100, 116, 139];
        }
    }
    out
}
fn app_svg(app: &App) -> String {
    let color = if app.color.is_empty() {
        "#64748b"
    } else {
        &app.color
    };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"256\" height=\"256\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{}{}</svg>\n", app.icon, "")
}
fn tint_image(image: &RgbaImage, tint: [u8; 3]) -> RgbaImage {
    let mut img = image.clone();
    for p in img.pixels_mut() {
        if p[3] != 0 {
            let lum = (u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000;
            for c in 0..3 {
                let base = u32::from(p[c]) as f32 * 0.25;
                let color = (u32::from(tint[c]) * lum / 255) as f32 * 0.75;
                p[c] = (base + color) as u8;
            }
        }
    }
    img
}
fn run() -> Result<(), String> {
    let (root, out, catalog, validate_only) = parse_args()?;
    let catalog = catalog.ok_or("a catalog path is required")?;
    let (apps, rows) = read_inputs(&root, &catalog)?;
    if validate_only {
        println!("catalog valid: {} apps", rows.len());
        return Ok(());
    }
    let out = out.ok_or("--out is required unless --validate-only is used")?;
    let base_path = root.join("botapp/icons/icon.png");
    if !base_path.is_file() {
        return Err("missing base artwork botapp/icons/icon.png".into());
    }
    let base = image::open(&base_path)
        .map_err(|e| format!("could not read base artwork: {e}"))?
        .to_rgba8();
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut base_sizes = HashMap::new();
    for size in SIZES {
        let resized = image::imageops::resize(&base, size, size, FilterType::Triangle);
        let dir = out.join("png").join(size.to_string());
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        fs::write(dir.join("general-bots.png"), png_bytes(&resized)?).map_err(|e| e.to_string())?;
        base_sizes.insert(size, resized);
    }
    let ico = SIZES
        .iter()
        .map(|s| Ok((*s, png_bytes(&base_sizes[s])?)))
        .collect::<Result<Vec<_>, String>>()?;
    write_ico(&out.join("general-bots.ico"), &ico)?;
    let mut icns = Vec::new();
    for (size, kind) in ICNS {
        let img = image::imageops::resize(&base, size, size, FilterType::Triangle);
        icns.push((kind, png_bytes(&img)?));
    }
    write_icns(&out.join("general-bots.icns"), &icns)?;
    let apps_dir = out.join("apps");
    fs::create_dir_all(&apps_dir).map_err(|e| e.to_string())?;
    for row in &rows {
        let app = &apps[&row.id];
        fs::write(
            apps_dir.join(format!("general-bots-{}.svg", row.id)),
            app_svg(app),
        )
        .map_err(|e| e.to_string())?;
        let tint = color(&app.color);
        let images = SIZES
            .iter()
            .map(|size| Ok((*size, png_bytes(&tint_image(&base_sizes[size], tint))?)))
            .collect::<Result<Vec<_>, String>>()?;
        write_ico(
            &apps_dir.join(format!("general-bots-{}.ico", row.id)),
            &images,
        )?;
        let mut app_icns = Vec::new();
        for (size, kind) in ICNS {
            let resized = image::imageops::resize(&base, size, size, FilterType::Triangle);
            app_icns.push((kind, png_bytes(&tint_image(&resized, tint))?));
        }
        write_icns(
            &apps_dir.join(format!("general-bots-{}.icns", row.id)),
            &app_icns,
        )?;
    }
    println!(
        "generated icons for {} apps from {}x{} artwork",
        rows.len(),
        base.width(),
        base.height()
    );
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("icon generation failed: {error}");
            ExitCode::FAILURE
        }
    }
}
