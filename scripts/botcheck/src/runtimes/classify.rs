#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language {
    Python,
    Node,
}

impl Language {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::Node => "node",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileKind {
    Artifact(Language),
    Rust,
    Python,
    JavaScript,
    Shell,
    Workflow,
    Build,
    Config,
    ShebangOnly,
    Other,
}

pub(super) fn botmodels(path: &str) -> bool {
    path.split('/')
        .next()
        .is_some_and(|part| part.eq_ignore_ascii_case("botmodels"))
}

pub(super) fn classify(path: &str) -> FileKind {
    let filename = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let name = filename
        .rsplit_once('.')
        .filter(|(name, suffix)| {
            matches!(*suffix, "tmpl" | "template" | "j2") || *suffix == "in" && name.contains('.')
        })
        .map_or(filename.as_str(), |(name, _)| name);
    let extension = name.rsplit_once('.').map(|(_, suffix)| suffix);
    if matches!(
        name,
        "package.json"
            | "package-lock.json"
            | "npm-shrinkwrap.json"
            | "pnpm-lock.yaml"
            | "pnpm-workspace.yaml"
            | "yarn.lock"
            | "bun.lock"
            | "bun.lockb"
            | "deno.json"
            | "deno.jsonc"
            | "deno.lock"
            | ".npmrc"
            | ".nvmrc"
            | ".node-version"
            | ".yarnrc.yml"
    ) {
        return FileKind::Artifact(Language::Node);
    }

    let python_source = matches!(extension, Some("py" | "pyw" | "pyi" | "pyx" | "ipynb"));
    let python_manifest = matches!(
        name,
        "pyproject.toml"
            | "pipfile"
            | "pipfile.lock"
            | "poetry.lock"
            | "pdm.lock"
            | "uv.lock"
            | ".python-version"
            | "pip.conf"
            | "tox.ini"
    ) || (name.starts_with("requirements.")
        || name.starts_with("requirements-"))
        && matches!(extension, Some("txt" | "in"));
    if python_source || python_manifest {
        return if !botmodels(path) {
            FileKind::Artifact(Language::Python)
        } else if python_source {
            FileKind::Python
        } else {
            FileKind::Other
        };
    }

    if path.starts_with(".github/workflows/")
        || path.starts_with(".forgejo/workflows/")
        || matches!(name, "action.yml" | "action.yaml")
        || matches!(
            name,
            ".gitlab-ci.yml" | ".travis.yml" | "azure-pipelines.yml"
        )
    {
        return FileKind::Workflow;
    }

    if name.starts_with("dockerfile")
        || name.starts_with("containerfile")
        || matches!(
            name,
            "makefile"
                | "gnumakefile"
                | "justfile"
                | "procfile"
                | "rakefile"
                | "jenkinsfile"
                | "vagrantfile"
        )
    {
        return FileKind::Build;
    }

    match extension {
        Some("rs") => FileKind::Rust,
        Some("js" | "mjs" | "cjs" | "ts" | "mts" | "cts" | "tsx" | "jsx") => FileKind::JavaScript,
        Some(
            "sh" | "bash" | "zsh" | "fish" | "ksh" | "ps1" | "psm1" | "bat" | "cmd" | "nsi" | "nsh"
            | "iss" | "wxs" | "wxi",
        ) => FileKind::Shell,
        Some("service" | "timer" | "desktop" | "mk" | "just" | "bb" | "bbappend") => {
            FileKind::Build
        }
        Some("json") if name.starts_with("tauri.") || name == "app-manifest.json" => {
            FileKind::Config
        }
        Some("yml" | "yaml")
            if name.starts_with("compose") || name.starts_with("docker-compose") =>
        {
            FileKind::Build
        }
        None => FileKind::ShebangOnly,
        _ => FileKind::Other,
    }
}
