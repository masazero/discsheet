# Code Signing Policy & Privacy Policy

## Status

- **Current status**: Preparing application for free Open Source code signing via **SignPath Foundation**. Existing releases prior to approval are unsigned; once approved, future official Windows releases will be signed via GitHub Actions and SignPath.io.
- **Planned attribution (upon approval)**: *Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).*

---

## Code Signing Policy

This policy applies to all official Windows release binaries and installers published for **DiscSheet** (`https://github.com/masazero/discsheet`).

### 1. Team Roles & Security

- **Committers / Authors**: Repository maintainer (`@masazero`), authorized to commit source code and build workflows to the `main` branch.
- **Reviewers**: Repository maintainer (`@masazero`) reviews all external pull requests before merging, with special attention to dependencies, build scripts, and `.github/workflows/` CI definitions.
- **Approvers**: Repository maintainer (`@masazero`) manually approves every signing request in SignPath before any release binary is signed.
- **Multi-Factor Authentication (MFA)**: All maintainers, committers, reviewers, and approvers are required to have MFA enabled on both GitHub and SignPath.

### 2. Build Provenance & Signing Scope

- **Trusted Build System**: All signed Windows binaries and installers are built exclusively from this public GitHub repository via GitHub Actions (`.github/workflows/build-windows.yml`) from verifiable source commits/tags. No locally built artifacts are submitted for signing.
- **Own Binaries Only**: Only binaries and installers authored and compiled by this project (`discsheet.exe`, `DiscSheet_<version>_x64-setup.exe`, `DiscSheet_<version>_x64_en-US.msi`) will be signed using the project's signing configuration.
- **Bundled Upstream OSS Binaries**: Official Windows binaries from the Xiph.Org Foundation's open-source FLAC project (`flac.exe`, `metaflac.exe`, `libFLAC.dll`) are downloaded from official Xiph.Org release archives during the GitHub Actions build and bundled unmodified inside the installer package. They are **not** re-signed with DiscSheet's certificate.
- **License**: DiscSheet is distributed strictly under the OSI-approved **MIT License** (`LICENSE`), with no proprietary components or commercial dual-licensing.

---

## Privacy Policy

**This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.**

DiscSheet collects **zero** telemetry, analytics, crash reports, advertising IDs, or personal user data. All settings and rip history are stored strictly locally on the user's machine (`%APPDATA%\DiscSheet\`).

Network requests are made **only** to the following third-party public APIs / services when the user inserts a CD, searches metadata/covers/lyrics, generates Japanese reading sort keys, or checks for application updates:

| Service | Purpose | Data Sent |
| :--- | :--- | :--- |
| **MusicBrainz** (`musicbrainz.org`) | CD metadata lookup (by DiscID or manual search) | CD TOC DiscID or user search query |
| **freedb JP / GnuDB** (`freedbtest.dyndns.org`, `gnudb.gnudb.org`) | Classic CDDB metadata lookup | CD TOC track offsets & DiscID |
| **AccurateRip** (`accuraterip.com`) | Bit-perfect rip verification & Read Offset calibration | CD TOC AccurateRip DiscID (`dBAR-*.bin` GET request only; no upload) |
| **Cover Art Archive** (`coverartarchive.org`) | Album artwork download | MusicBrainz Release / Release-Group ID |
| **Apple iTunes Search API** (`itunes.apple.com`) | Manual metadata & album artwork lookup | Album / artist search query |
| **LRCLIB** (`lrclib.net`) | Optional batch lyrics fetch (user-initiated) | Track title, artist, album, duration |
| **Wikipedia JP** (`ja.wikipedia.org`) | Optional Japanese reading (`Sort`) generation | Artist / album / track name |
| **GitHub Releases API** (`api.github.com`, `github.com`) | App update check & installer download | Repository version check (optional user-configured token stored locally if used) |

Please refer to each respective service's privacy policy for how they handle standard HTTP API requests.

---

## 日本語サマリー（コード署名・プライバシーポリシー）

- **ライセンス・ビルド透明性**：DiscSheet は MIT ライセンスの完全オープンソースソフトであり、配布される Windows インストーラはすべて本公開リポジトリから GitHub Actions 上で自動ビルドされます。
- **署名対象**：DiscSheet 本体の実行ファイルおよびインストーラのみを署名対象とし、同梱する Xiph.Org 公式の `flac.exe` / `metaflac.exe` / `libFLAC.dll` は無改変のオープンソースバイナリとして同梱します（再署名は行いません）。
- **プライバシー**：DiscSheet はユーザーの個人情報・利用統計・テレメトリを一切収集・送信しません。外部通信はユーザーの操作（CD 照合・ジャケット／歌詞検索・読み取得・更新確認）に必要な公開 API のみに限定されます。
