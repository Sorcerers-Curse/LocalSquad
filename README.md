<div align="center">

# LocalSquad

A decentralized LAN messenger for Windows, written in Rust.

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Windows](https://img.shields.io/badge/Platform-Windows-0078D4?style=flat-square)
![Network](https://img.shields.io/badge/Network-LAN-238636?style=flat-square)
![Languages](https://img.shields.io/badge/Languages-10-5865F2?style=flat-square)
![Status](https://img.shields.io/badge/Status-In_development-orange?style=flat-square)

[Overview](#overview) 路 [Features](#features) 路 [Getting started](#getting-started) 路 [Localization](#localization) 路 [Contributing](#contributing)

[![Download LocalSquad](https://img.shields.io/badge/Download-LocalSquad-238636?style=for-the-badge&logo=github&logoColor=white)](https://github.com/Sorcerers-Curse/LocalSquad/releases)

</div>

## Overview

**LocalSquad** is a LAN-first communication application designed to bring the convenience of modern messengers to local networks without relying on centralized cloud infrastructure.

The idea is simple: connect computers to the same local network, launch LocalSquad, discover other users and communicate directly. No external messaging server is required by the intended architecture.

LocalSquad is designed for home networks, LAN parties, classrooms, laboratories, offices and isolated network environments.

馃殌 [Quick Start](https://github.com/Sorcerers-Curse/LocalSquad/releases)

## Features

The project is being developed around the following capabilities:

| Feature | Description |
| --- | --- |
| Automatic peer discovery | Find other LocalSquad users on the local network. |
| Direct messaging | Exchange private messages with discovered peers. |
| Voice communication | Make voice calls over the local network. |
| Local message history | Keep conversation history on each user's own computer. |
| File transfers | Send files up to 64 MiB with recipient approval and SHA-256 verification. |
| Chat search | Press **Ctrl+F** to search the current conversation. |
| Bookmarks | Save messages privately and find them later. |
| Replies and copying | Quote a message, jump to the original or copy its text. |
| Push-to-talk | Hold **Ctrl+Space** to speak while the app is in focus. |
| Do not disturb | Silence alerts and decline incoming calls and file offers while still receiving messages. |
| Offline operation | Communicate within a LAN without an internet connection. |
| Multilingual interface | Ten languages, with room for community translations. |
| Native desktop experience | A dedicated Windows application written in Rust. |

> LocalSquad is under active development. Feature availability and stability may vary between builds.

## Why LocalSquad?

Most modern communication platforms depend on remote servers, online accounts and internet connectivity. LocalSquad takes a different approach: communication should remain possible even when the outside world is unreachable.

- **Local-first:** conversations belong on the local network.
- **Independent:** no reliance on a third-party messaging cloud is intended.
- **Private by design:** message history is stored locally rather than in a centralized conversation database.
- **Accessible:** automatic discovery reduces the need for manual network configuration.
- **Extensible:** community contributions and new translations are welcome.

## How it works

```mermaid
flowchart LR
    A[LocalSquad 路 User A] <--> N[Local network]
    B[LocalSquad 路 User B] <--> N
    C[LocalSquad 路 User C] <--> N
    A --- HA[(Local history A)]
    B --- HB[(Local history B)]
    C --- HC[(Local history C)]
```

Each instance discovers available peers, establishes communication over the LAN and maintains its own conversation history. The diagram represents the intended high-level architecture, not a protocol specification.

## Getting started

### Requirements

- Windows computer
- A local Ethernet or Wi-Fi network
- Another computer running LocalSquad for peer communication
- Microphone and audio output for voice calls

### Quick Start

Go to the [releases page](https://github.com/Sorcerers-Curse/LocalSquad/releases) and install the required version. Unpack the archive and run the executable file.

### Build from source

Install the [Rust toolchain](https://rustup.rs/) and [Git](https://git-scm.com/). On Windows, the MSVC Rust toolchain may also require the Visual Studio C++ Build Tools.

Clone this repository using its GitHub **Code** menu, open the project directory containing `Cargo.toml`, and run:

```powershell
cargo build --release
```

### Connect to other users

1. Connect the computers to the same local network.
2. Launch LocalSquad on each computer.
3. Allow the application through Windows Firewall for the appropriate trusted network profile if prompted.
4. Select a discovered user and start a conversation.

If discovery fails, check firewall rules, Wi-Fi client isolation and network segmentation. Do not disable your firewall entirely.

## Localization

LocalSquad is intended to support the following languages:

| Language | Native name | Locale |
| --- | --- | --- |
| English | English | `en` |
| German | Deutsch | `de` |
| Spanish | Español | `es` |
| French | Français | `fr` |
| Chinese | 中国人 | `zh` |
| Japanese | 日本語 | `ja` |
| Korean | 한국인 | `ko` |
| Vietnamese | Tiếng Việt | `vi` |
| Russian | Русский | `ru` |
| Ukrainian | Українська | `uk` |

### Adding a translation

Community translators are welcome. Use the existing localization resources as a reference:

1. Fork the repository.
2. Copy an existing language resource, preferably English.
3. Translate the displayed strings without changing their identifiers or formatting placeholders.
4. Register the new language using the project's existing localization mechanism, if required.
5. Test the interface for missing strings, text clipping and character rendering.
6. Submit a pull request describing the new locale.

Use UTF-8 encoding and preserve placeholders, escape sequences and line breaks. The locale identifiers above are conventional language codes; follow the actual resource naming scheme in the source tree.

## Privacy and security

LocalSquad is designed to minimize dependence on external infrastructure. However, local networking alone does not guarantee confidentiality or protection against malicious peers.

Until the communication protocol and storage protections have been independently verified, use LocalSquad on trusted networks and avoid transmitting highly sensitive information. Local message history should be protected using appropriate operating-system access controls and disk encryption.

Do not expose the application directly to the public internet unless that deployment mode is explicitly supported and secured.

## Contributing

Contributions are welcome, including bug fixes, Rust code improvements, interface refinements, translations, documentation and network compatibility testing.

For bug reports, include the application version, Windows version, relevant network configuration, reproduction steps and expected behavior. Remove personal information from logs before sharing them.

## License

[MIT License](https://github.com/Sorcerers-Curse/LocalSquad/blob/main/LICENSE)
