# Chapter 01: Run and Talk 🟡 BETA

This chapter starts a local stack, opens a chat window and points each reader to the page for the next task.

![Desktop app categories: Chat, Files and Settings are the first stops after a local run.](../assets/guides/desktop-map.svg)

## What You'll Achieve

1. Run the binary and check the health endpoint.
2. Open the suite at `http://localhost:3000`.
3. Have a first conversation.
4. Find the page for installation, sessions or the lite path.

## Choose Your Path

| Task | Page |
|---|---|
| Run the stack in the shortest form | [Quick Start](./quick-start.md) |
| See how the product fits together | [Overview](./overview.md) |
| Check dependencies and ports | [Installation](./installation.md) |
| Understand a first thread | [First Conversation](./first-conversation.md) |
| Follow a chat session across channels | [Sessions and Channels](./sessions.md) |
| Use the small edition | [GB Lite guide](../lite/index.md) |

## The 30-Second Version

```bash
./botserver
curl -s http://localhost:8080/health
```

Open `http://localhost:3000` and send a short question. Bootstrap creates `botserver-stack/` and deploys the default bot; progress is verified with the health endpoint, not by a fixed elapsed time.

## How It Works

| Stage | What to look for |
|---|---|
| Bootstrap | Components pinned in `botserver/3rdparty.toml` are installed |
| Bot discovery | `drive_monitor` registers bots from Drive prefixes |
| Turn | The prompt, history, documents and tools are assembled |
| Reply | The answer is written in the chat window |

## Topics in This Chapter

### [Overview](./overview.md)

The parts of the product and the guide that covers each one.

### [Quick Start](./quick-start.md)

Run the stack and reach a first answer.

### [Installation](./installation.md)

Dependencies, packages, ports and verification.

### [First Conversation](./first-conversation.md)

Which bot files supply the answer.

### [Sessions and Channels](./sessions.md)

How a thread is kept and how identity is resolved.

## Coming From Executive Vision?

Start with the files: `PROMPT-{CHANNEL}.md` in `.gbot/`, tools in `.gbdialog/` and documents in `.gbkb/`. The [Overview](./overview.md) maps them to the four guides; no feature claim is made here beyond what those files contain.

## Prerequisites

1. Run `./PROD-DEPENDENCIES.sh --check` on the host.
2. Install what the check reports with `sudo ./PROD-DEPENDENCIES.sh --install`.
3. Confirm the API health check before you open the suite.

Host sizing belongs in [Hardware](../11-hardware-scaling/hardware.md), not in this chapter.

## Next Step

**[Quick Start](./quick-start.md)** — run the stack, then continue in [GB Lite](../lite/index.md) for daily use.

![General Bots mark](../assets/gb-logo.svg)

## Related

- [Quick Start](./quick-start.md)
- [GB Lite guide](../lite/index.md)
- [Desktop guide](../desktop/index.md)
