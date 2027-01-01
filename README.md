<p align="center">
  <img src="public/icon.png" alt="DiscSheet" width="96" height="96" />
</p>

<h1 align="center">DiscSheet</h1>

<p align="center">
  <strong>設定不要でビットパーフェクト。Excel 感覚でタグ整理。</strong><br />
  モダンな Windows 10/11 (x64) 向け <strong>FLAC 1.5.0 CDリッパー ＆ SuperTagEditor 代替タグエディタ</strong>
</p>

<p align="center">
  <a href="https://github.com/masazero/discsheet/releases/latest">
    <img src="https://img.shields.io/github/v/release/masazero/discsheet?style=flat-square&label=Latest%20Release&color=2563eb" alt="Latest Release" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=flat-square" alt="Windows x64" />
  <img src="https://img.shields.io/badge/FLAC-1.5.0%20Bundled-16a34a?style=flat-square" alt="FLAC 1.5.0" />
  <a href="https://github.com/masazero/discsheet/actions/workflows/build-windows.yml">
    <img src="https://img.shields.io/badge/Build-GitHub%20Actions%20Public-111827?style=flat-square" alt="Built on GitHub Actions" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/masazero/discsheet?style=flat-square" alt="MIT License" />
  </a>
</p>

<p align="center">
  <a href="https://github.com/masazero/discsheet/releases/latest"><strong>▶ 最新インストーラをダウンロード (Windows x64)</strong></a>
  &nbsp;·&nbsp;
  <a href="#主な機能">主な機能</a>
  &nbsp;·&nbsp;
  <a href="#セキュリティとコード署名・プライバシーポリシー">セキュリティ・コード署名</a>
  &nbsp;·&nbsp;
  <a href="#english-overview">English Overview</a>
</p>

---

<p align="center">
  <img src="docs/screenshots/cd-ripper.png" alt="DiscSheet CDリッピング ＆ Excelライク タグ編集画面" width="900" />
</p>

<details>
<summary>設定・エンコーダプラグイン画面を見る</summary>
<p align="center">
  <img src="docs/screenshots/settings-plugins.png" alt="DiscSheet 設定・エンコーダプラグイン画面" width="900" />
</p>
</details>

## なぜ DiscSheet？

- **EAC のような難解な初期設定は不要**：市販 CD を入れるだけで **AccurateRip v1/v2 ＋ 別プレス照合 ＋ 隣接セクタ厳密オフセット補正 ＋ FLAC 1.5.0 `--verify`** がそのまま動きます。ドライブ固有の Read Offset もボタン 1 つで自動実測・機種別保存できます。
- **SuperTagEditor (STE) の現代版代替**：取り込み前の CD タグも、既存の FLAC / MP3 / M4A ライブラリも、**Excel 感覚のスプレッドシート**（`Ctrl+Enter` 一括適用・範囲貼付・オートフィル・Undo/Redo・ファイル名⇔タグ変換・フォルダ階層整理）で一気に片付きます。
- **日本の CD に本気で対応**：MusicBrainz / freedb日本語 / GnuDB の並列取得＆ハイブリッド補完、iTunes JP 検索、**Windows MS-IME ＋ Wikipedia による Sort(読み) 自動生成**、**CD-Extra（マルチセッション）の Session 1 厳密読込**まで標準搭載しています。

---

## 主な機能

### 1. 高精度 CD リッピング（設定いらずのビットパーフェクト設計）
- **AccurateRip v1 / v2 ＆ 別プレス（Pressing Offset）自動照合**
  - トラック前後の隣接セクタまで直接読み込む厳密な Read Offset 補正に対応（曲間が短い曲やノンストップ盤でも偽エラーを防止）。
  - プレス工場違いで数サンプル位置がズレた別プレス盤も `dBAR` の 450 セクタ窓 CRC から自動検証。
  - 読み取りエラーや AR 不一致時は、遠方セクタシークによるドライブキャッシュ回避（Cache Defeat）リトライを自動実行。
- **ドライブ Read Offset 自動キャリブレーション ＆ 詳細診断**
  - 市販音楽 CD を 1 枚入れて「Read Offset 自動検出」を押すだけで、光学ドライブ固有の正確なオフセットを 1〜2 秒で実測し機種名ごとに自動保存。
  - SCSI MMC 問い合わせにより、ファームウェア・キャッシュ容量・最大読込速度・C2 / Accurate Stream・CD-Text・マルチセッション対応可否を一覧診断。
- **CD-Extra / マルチセッション厳密 Session 1 読込（Blue Book 準拠）**
  - `IOCTL_CDROM_READ_TOC_EX`（Full TOC）で Session 1 の正確な Lead-Out を取得し、データトラックを安全に除外（未対応ドライブでも Blue Book 11,400 セクタ規約で自動保護）。
- **独立した二重検証（AR × FLAC Verify）**
  - **AccurateRip (`AR`)**：CD 読込データのオンライン 1 ビット照合
  - **FLAC Verify (`--verify` / `flac -t`)**：エンコード直後のデコード＆ MD5 整合性検証
- **イジェクト後も結果が消えない ＆ 永続リッピング履歴**
  - 完了時に自動イジェクトしても画面の AR / Verify 結果をそのまま保持（次の CD を挿入すると自動で次ディスクへ切替）。
  - 毎回の結果（トラック別 AR / Verify / 圧縮率・詳細ログ全文・出力フォルダ）を最大 200 件自動保存し、アプリ再起動後も「履歴・ログ」からいつでも確認・STE タグ編集へ遷移可能。
- **快適な連続取り込みワークフロー**
  - CD 挿入自動検知、マルチディスク（2 枚組等）のアルバム情報＆ジャケット自動引継ぎ、リアルタイム CD 直接試聴（シーク・連続再生対応）、既取得スキップ・途中再開・1 曲単位の再リッピング。
  - 公式 **FLAC 1.5.0** 同梱（`-8 --verify -j 8`）、CUE シート (`.cue`)・検証ログ (`.log`)・`folder.jpg` 自動出力、任意でメタデータのみの **ReplayGain タグ付与**（デフォルト無効・PCM 無改変）。

### 2. マルチ CDDB フルタグ取得 ＆ ハイブリッド補完
- **MusicBrainz / freedb日本語 / GnuDB** を並列照合し、**ジャンル・レーベル・規格品番・Disc 番号・作曲・作詞・編曲・コメント**まで自動取得。
- 複数 DB が同時ヒットした場合は欠損項目を相互に自動補完（例：MusicBrainz に無いジャンルを freedb日本語 から自動補完）。
- TOC 未登録の CD も **規格品番 / iTunes JP 検索**からワンクリック反映。
- **ジャケット画像取得**：Cover Art Archive / iTunes JP・US からの 4 段階自動取得に加え、アプリ内 **Web 画像検索一覧**・DB 候補・URL・ドラッグ＆ドロップ・`Ctrl+V` 貼付・自動リサイズに対応。

### 3. Excel ライク タグエディタ（SuperTagEditor 代替）
- **ID3v2.3 標準タグ列を最初からすべて表示**：CD 取り込み・タグエディタの両方で主要タグを一覧編集でき、表示列のカスタマイズも自動保存。
- **幅広い対応フォーマット**：`.flac` / `.mp3` / `.m4a` (ALAC・AAC) / `.opus` / `.ogg` / `.wav` / `.aiff` / `.wv` / `.ape` / `.mpc` の再帰スキャンと詳細音声スペック表示（Stereo / Joint Stereo / Mono・サンプルレート・ビット深度・VBR/CBR）。
- **Excel ショートカット完全対応**：矢印移動・範囲選択・オートフィル・Undo/Redo・一括置換・連番・`Ctrl+Enter`（選択範囲一括適用）・`Ctrl+V`（全セル貼付）・`Ctrl+D` / `Ctrl+R`・文字整形（全角→半角・`feat.`統一・波ダッシュ・英語 Title Case）。
- **実ファイル同期の視覚化 ＆ タグ互換性マトリクス**：未保存セルのハイライト・`Ctrl+S` 一括保存・FLAC 一括 MD5 破損検査・`Vorbis / ID3v2.3 / ID3v2.4 / MP4 / APEv2` ごとの **`◎標準 / △拡張 / ✕非対応`** 表示。
- **日本語 Sort(読み) 自動生成 ＆ 歌詞一括取得**：MS-IME (`IFELanguage`) ＋ Wikipedia によるひらがな／カタカナ読み生成、LRCLIB による通常／同期歌詞 (`.lrc`) 取得。
- **ファイル名 ⇔ タグ変換・フォルダ階層一括整理・右クリックメニュー連携**：エクスプローラの右クリック「DiscSheet でタグ編集」やドラッグ＆ドロップから即起動。

### 4. 外部エンコーダプラグイン ＆ 自動アップデート
- `%APPDATA%\DiscSheet\encoders\` に `lame.exe` / `qaac64.exe` / `opusenc.exe` / `ffmpeg.exe` 等を置くだけで出力形式を自由に拡張可能。
- GitHub Releases 連携のアプリ内自動アップデートに対応。

---

## インストール（Windows 10 / 11 x64）

1. [Releases ページ](https://github.com/masazero/discsheet/releases/latest) から **`DiscSheet_x.x.x_x64-setup.exe`**（おすすめ / NSIS）または **`.msi`** をダウンロードして実行します。
2. インストール完了後はアプリ右上の更新ボタンからワンクリックで最新版へアップデートできます。

## セキュリティとコード署名・プライバシーポリシー

- **公開ソースコード ＆ GitHub Actions クラウド自動ビルド**：配布しているインストーラはすべて本リポジトリの公開ソースコードから [GitHub Actions (`build-windows.yml`)](.github/workflows/build-windows.yml) 上で自動ビルド・アップロードされており、ローカル環境での改変は入っていません。各リリースの SHA-256 ハッシュも GitHub Releases 上で確認できます。
- **コード署名・プライバシーポリシー**：詳細は [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) をご覧ください（テレメトリ・個人情報収集ゼロ／OSS 無料コード署名プログラム SignPath Foundation 申請準備中）。
- **Windows SmartScreen の表示について**：署名反映前のリリースでは初回実行時に「Windows によって PC が保護されました」と表示される場合があります。内容をご確認のうえ **「詳細情報」→「実行」** で続行してください（気になる方は下の「自分でビルドする」手順からご自身の PC でソースコードから直接ビルドすることもできます）。

## 開発・自分でビルドする

必要環境：Node.js 22+、Rust (stable)、Windows 10/11（MSVC Build Tools + WebView2）

```powershell
git clone https://github.com/masazero/discsheet.git
cd discsheet
npm install
npm run tauri build
```

---

## English Overview

**DiscSheet** is a modern, zero-config **Windows 10/11 (x64) FLAC 1.5.0 CD Ripper & Excel-like Batch Tag Editor** built with **Tauri v2 + Rust + React**.

- **Zero-Config Bit-Perfect CD Ripping**: Native Win32 CD-DA extraction (`IOCTL_CDROM_RAW_READ`), **AccurateRip v1/v2 + cross-pressing offset verification**, strict adjacent-sector Read Offset extraction, **1-click Drive Read Offset Auto-Calibration** (via AccurateRip frame-450 offset CRC), cache-defeat secure retries, independent **FLAC 1.5.0 `--verify`**, Blue Book **CD-Extra / multisession Session 1** strict reading (`IOCTL_CDROM_READ_TOC_EX`), and persistent rip history that survives auto-eject.
- **Full Multi-DB Metadata & Artwork**: Parallel lookup across **MusicBrainz** (with genres, labels, composer/lyricist/arranger work & recording relations), **freedb JP**, **GnuDB**, and **iTunes**, with automatic cross-DB hybrid enrichment and built-in Cover Art Archive / iTunes / Web image picker.
- **Excel-like Tag Workbench**: Recursive batch editing for FLAC, MP3, M4A (ALAC/AAC), Opus, Ogg, WAV, AIFF, WavPack, and APE with spreadsheet shortcuts (`Ctrl+Enter`, multi-cell paste, autofill, undo/redo), tag-version compatibility matrix (`Vorbis / ID3v2.3 / ID3v2.4 / MP4 / APEv2`), LRCLIB batch lyrics, filename ↔ tag converter, and tag-to-folder organizer.
- **Open Source, Privacy & Code Signing Policy**: Strictly MIT-licensed with zero telemetry or personal data collection. Every Windows `.exe` / `.msi` release is built directly from this public repository on GitHub Actions. See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) for our code signing & privacy policy, and download the latest release from [GitHub Releases](https://github.com/masazero/discsheet/releases/latest).

---

## ライセンス

[MIT License](LICENSE) — 同梱の公式 `flac.exe` / `metaflac.exe` / `libFLAC.dll` は Xiph.Org Foundation のライセンスに従います。
