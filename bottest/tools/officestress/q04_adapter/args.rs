//! CLI contract for the Q04 workload adapter (#4718).

const USAGE: &str = "usage: office_q04_adapter --app <docs|sheets|slides> \
--class <small|typical|large> --fixture <path> --mode <cold|warm> \
--iteration <n> --sample-file <path>";

pub(crate) struct Args {
    pub app: String,
    pub fixture: String,
    pub sample_file: String,
}

fn take_value(
    argv: &[String],
    index: &mut usize,
    inline: Option<&str>,
    argument: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        if value.is_empty() {
            return Err(format!("{argument}: expected a non-empty value"));
        }
        return Ok(value.to_string());
    }
    *index += 1;
    argv.get(*index)
        .filter(|value| !value.is_empty())
        .cloned()
        .ok_or_else(|| format!("{argument}: expected a value\n{USAGE}"))
}

impl Args {
    pub(crate) fn parse(argv: &[String]) -> Result<Self, String> {
        let mut app = None;
        let mut class = None;
        let mut fixture = None;
        let mut mode = None;
        let mut iteration = None;
        let mut sample_file = None;
        let mut index = 0usize;
        while index < argv.len() {
            let raw = &argv[index];
            let (name, inline) = match raw.split_once('=') {
                Some((left, right)) if left.starts_with("--") => (left, Some(right)),
                _ => (raw.as_str(), None),
            };
            match name {
                "--app" => app = Some(take_value(argv, &mut index, inline, "--app")?),
                "--class" => class = Some(take_value(argv, &mut index, inline, "--class")?),
                "--fixture" => fixture = Some(take_value(argv, &mut index, inline, "--fixture")?),
                "--mode" => mode = Some(take_value(argv, &mut index, inline, "--mode")?),
                "--iteration" => {
                    let value = take_value(argv, &mut index, inline, "--iteration")?;
                    let parsed = value
                        .parse::<u32>()
                        .map_err(|_| format!("--iteration: invalid positive integer '{value}'"))?;
                    if parsed == 0 {
                        return Err("--iteration: must be at least 1".to_string());
                    }
                    iteration = Some(parsed);
                }
                "--sample-file" => {
                    sample_file = Some(take_value(argv, &mut index, inline, "--sample-file")?)
                }
                // The harness may include these fixture metadata placeholders
                // in the command template; the adapter only needs the path and app.
                "--format" | "--fixture-id" | "--id" | "--fixture-bytes" => {
                    take_value(argv, &mut index, inline, name)?;
                }
                "-h" | "--help" => return Err(USAGE.to_string()),
                other => return Err(format!("unknown argument '{other}'\n{USAGE}")),
            }
            index += 1;
        }
        let app = required(app, "--app")?;
        if !matches!(app.as_str(), "docs" | "sheets" | "slides") {
            return Err(format!("--app: unsupported app '{app}'"));
        }
        let class = required(class, "--class")?;
        if !matches!(class.as_str(), "small" | "typical" | "large") {
            return Err(format!("--class: unsupported class '{class}'"));
        }
        let mode = required(mode, "--mode")?;
        if !matches!(mode.as_str(), "cold" | "warm") {
            return Err(format!("--mode: expected cold or warm, got '{mode}'"));
        }
        let fixture = required(fixture, "--fixture")?;
        if iteration.is_none() {
            return Err(format!("--iteration is required\n{USAGE}"));
        }
        Ok(Self {
            app,
            fixture,
            sample_file: required(sample_file, "--sample-file")?,
        })
    }
}

fn required(value: Option<String>, argument: &str) -> Result<String, String> {
    value.ok_or_else(|| format!("{argument} is required\n{USAGE}"))
}
