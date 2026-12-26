# Cargo feature profiles

The `[features]` section of [botserver/Cargo.toml](https://github.com/generalbots/generalbots/blob/main/botserver/Cargo.toml) controls which code is compiled.

| Profile | Includes |
|---|---|
| `default` | `all-apps` and `botcore/default` |
| `all-apps` | `allbutooxmlsdk` plus Docs, Slides, connectors, browser policy, memory, agent workspaces and other services |
| `allbutooxmlsdk` | Suite features including Sheet, Paper and Meet without the Docs and Slides SDK consumers |
| `full` | Chat, People, Mail, Tasks, Calendar, Drive, Docs, LLM, cache, compliance and tax |
| `chat` | Automation, cache and `botcore/chat` |

## Inspect a build

Run from the repository root. The first command lists enabled feature dependencies in the default build. The second isolates the dependency tree for `chat`.

```sh
cargo tree -p botserver -e features
cargo tree -p botserver -e features --no-default-features --features chat
```

For launcher visibility, see [product settings](../12-ecosystem-reference/product-branding.md). For platform support, see the [build tiers](../07-user-interface/app-support-matrix.md).
