use super::common::compile_regex;

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = if i < 20 {
                ((b & c) | ((!b) & d), 0x5A82_7999)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9_EBA1)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC)
            } else {
                (b ^ c ^ d, 0xCA62_C1D6)
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (index, word) in [h0, h1, h2, h3, h4].iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn uuid5(name: &str) -> String {
    let namespace: [u8; 16] = [
        0x6b, 0xa7, 0xb8, 0x12, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4,
        0x30, 0xc8,
    ];
    let mut data = namespace.to_vec();
    data.extend_from_slice(name.as_bytes());
    let hash = sha1(&data);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub(super) fn run_id(branch: &str) -> String {
    uuid5(&format!("gb-sample:run:{branch}"))
}

pub(super) fn row_id(branch: &str, module: &str, key: &str) -> String {
    uuid5(&format!("gb-sample:{branch}:{module}:{key}"))
}

pub(super) struct Module {
    pub(super) name: String,
    pub(super) apps: Vec<String>,
    pub(super) tables: Vec<String>,
    pub(super) planned: usize,
}

pub(super) struct Pack {
    pub(super) app: String,
    pub(super) module: String,
    pub(super) status: String,
}

fn strings_of(text: &str) -> Vec<String> {
    let re = compile_regex(r#""([^"]*)""#);
    re.captures_iter(text)
        .map(|caps| caps[1].to_string())
        .collect()
}

pub(super) fn modules(inventory: &str) -> Vec<Module> {
    let re = compile_regex(r#"ModuleSpec\s*\{([\s\S]*?)\n\s{4}\},"#);
    let name_re = compile_regex(r#"name:\s*"([^"]+)""#);
    let apps_re = compile_regex(r#"apps:\s*&\[([\s\S]*?)\]"#);
    let tables_re = compile_regex(r#"tables:\s*&\[([\s\S]*?)\]"#);
    let planned_re = compile_regex(r#"planned_rows:\s*(\d+)"#);
    let mut found = Vec::new();
    for caps in re.captures_iter(inventory) {
        let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let name = match name_re
            .captures(body)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
        {
            Some(name) => name,
            None => {
                assert!(false, "name");
                continue;
            }
        };
        let apps_text = match apps_re.captures(body).and_then(|c| c.get(1)).map(|m| m.as_str()) {
            Some(apps) => apps,
            None => {
                assert!(false, "apps");
                continue;
            }
        };
        let tables_text = match tables_re
            .captures(body)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
        {
            Some(tables) => tables,
            None => {
                assert!(false, "tables");
                continue;
            }
        };
        let planned = match planned_re
            .captures(body)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<usize>().ok())
        {
            Some(planned) => planned,
            None => {
                assert!(false, "planned");
                continue;
            }
        };
        found.push(Module {
            name,
            apps: strings_of(apps_text),
            tables: strings_of(tables_text),
            planned,
        });
    }
    found
}

pub(super) fn app_packs(inventory: &str) -> Vec<Pack> {
    let re = compile_regex(
        r#"pack!\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,\s*(Supported|Unsupported|Blocked)\s*,\s*"([^"]*)"\s*\)"#,
    );
    re.captures_iter(inventory)
        .map(|caps| Pack {
            app: caps[1].to_string(),
            module: caps[2].to_string(),
            status: caps[3].to_string(),
        })
        .collect()
}

