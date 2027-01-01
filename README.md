# Oryxis · UI improvements

A personal fork of [Wilson Glasser’s Oryxis](https://github.com/wilsonglasser/oryxis), a native SSH and remote desktop client written in Rust.

## Highlights

- **Host cards** — Edit a host directly from its card, see its group and check how many hosts match your search.
- **Pinned hosts** — Keep frequently used hosts at the top and use **Ungrouped** to find hosts outside folders.
- **SSH keys** — Install a public key from Keychain on one SSH account and optionally verify the login before switching the saved host to that key.
- **Themes** — Set a shared **Icons** color independently of **Accent** in the app theme editor.

## Building from source

Install [Rust and the platform dependencies](https://github.com/wilsonglasser/oryxis#building-from-source), then run the following commands.

```sh
git clone --branch ui/improvements https://github.com/mortefy/oryxis.git
cd oryxis
cargo run --locked -p oryxis-app --bin oryxis
```

The default branch, `ui/improvements`, combines all four features. [`main`](https://github.com/mortefy/oryxis/tree/main) tracks upstream.

<a name="roadmap"></a><a name="code-signing-policy"></a>

[Upstream documentation](https://github.com/wilsonglasser/oryxis#readme) · [Roadmap](https://github.com/wilsonglasser/oryxis#roadmap) · [Code signing policy](https://github.com/wilsonglasser/oryxis#code-signing-policy)

Copyright (C) 2026 Wilson Glasser · [AGPL-3.0-or-later](LICENSE) · [Notice](NOTICE)
