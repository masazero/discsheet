<p align="center">
  <img src="public/icon.png" alt="DiscSheet" width="96" height="96" />
</p>

<h1 align="center">DiscSheet</h1>

<p align="center">
  モダンな Windows 10/11 (x64) 向け <strong>FLAC 1.5.0 CDリッパー ＆ Excelライク タグエディタ（SuperTagEditor 代替）</strong>
</p>

<p align="center">
  <a href="https://github.com/masazero/discsheet/releases/latest"><strong>最新インストーラをダウンロード (Windows x64)</strong></a>
</p>

---

## 主な機能

### CDリッピングモード
- **Win32 ネイティブ光学ドライブ読込 ＆ 詳細ハードウェア情報**: TOC取得・セキュアCDDA読取・AccurateRip ドライブ Read Offset 自動校正（手動補正対応）・SCSI MMC 詳細情報（ファームウェア・キャッシュ容量・最大速度・C2 / Accurate Stream・対応メディア）・**CD挿入自動検知**・完了時自動イジェクト
- **独立したビットパーフェクト検証**:
  - **AccurateRip v2 (`AR`)**: オンラインDBと1ビット単位で照合
  - **FLAC Verify (`--verify` / `flac -t`)**: エンコード直後にデコード＆MD5整合性を独立検証
- **マルチディスク連続取り込み支援**: 2枚組・複数枚組 CD のアルバム情報・ジャケットを次 Disc へ自動引継ぎ、`Disc 1 / Disc 2` サブフォルダ分けまたは `1-01` 連番出力に対応
- **マルチCDDB並列照合**: **MusicBrainz + Cover Art Archive** / **freedb日本語** / **GnuDB** 並列取得 ＋ **規格品番 / iTunes JP 手動検索**
- **リアルタイム CD 直接試聴**: ローカル WAV ストリーミングにより待ち時間ほぼゼロ・フル尺・シーク対応・前/次曲＆連続再生対応（取り込み済み曲はローカル FLAC を即再生）
- **既取得スキップ・途中再開・1曲単位の再リッピング**: 出力先ファイルを自動検出し、未完了トラックのみ再開可能
- **公式 FLAC 1.5.0 同梱**: `-8 --verify -j 8` マルチスレッド圧縮、**CUEシート (.cue)**・**検証ログ (.log)**・**folder.jpg** 自動出力、任意で **ReplayGain タグ付与**（デフォルト無効・PCM無改変）

### フォルダタグ編集モード（SuperTagEditor 代替）
- **ドラッグ＆ドロップ ＆ エクスプローラ右クリック連携**: ウィンドウへフォルダ／音声ファイルを直接ドロップするか、設定から登録できる右クリックメニュー「DiscSheet でタグ編集」から即座に編集開始
- **幅広いフォーマット対応**: `.flac` / `.mp3` / `.m4a` (ALAC・AAC) / `.opus` / `.ogg` / `.wav` / `.aiff` / `.wv` / `.ape` / `.mpc` の再帰スキャンと詳細音声スペック表示（Stereo / Joint Stereo / Mono・サンプルレート・ビット深度・ビットレート・VBR/CBR・ファイルサイズ）
- **Excel ライクなスプレッドシート編集 ＆ 表記ゆれクリーニング**:
  - 矢印移動・範囲選択・オートフィル・Undo/Redo・一括置換・連番・**文字整形メニュー**（おまかせ一括・全角→半角・`feat.`統一・波ダッシュ整理・Instrumental括弧統一・英語Title Case）
  - `Ctrl+Enter`（選択範囲へ一括適用）・`Ctrl+V`（単一値の選択範囲全セル貼付）・`Ctrl+D` / `Ctrl+R`・`Ctrl+A`・`F2`・`Delete`
- **実ファイル同期の視覚化**: 未保存変更のセル単位ハイライト・変更前後ツールチップ・行単位破棄・`Ctrl+S` 一括書き込み・既存 FLAC の一括 MD5 破損検査
- **タグバージョン管理＆互換性マトリクス**:
  - `Vorbis Comment` / `ID3v2.3`（標準・推奨） / `ID3v2.4` / `ID3v1` / `MP4 Atom` / `APEv2` / `RIFF INFO` を常時表示
  - 表示列カスタマイズ画面・列ヘッダーに **`◎ 標準` / `△ 拡張(TXXX等)` / `✕ 非対応`** と具体的な格納フレーム名を表示（表示列・全設定を自動保存）
- **日本語 Sort(読み) 自動生成 ＆ 歌詞一括取得**: Windows 標準 MS-IME (`IFELanguage`) + Wikipedia 日本語版による高精度なひらがな／カタカナ読み生成、および **LRCLIB** 連携による歌詞（通常／同期 `.lrc`）一括取得
- **ファイル名 ⇔ タグ相互変換 ＆ タグ→フォルダ階層一括整理**: プレビュー確認付きでタグ情報からフォルダ階層へ安全に一括移動（関連ファイル移動・空フォルダ削除対応）

### ジャケット検索＆最適化
- 4段階の自動取得（Cover Art Archive / iTunes JP・US）に加え、アプリ内 **Web画像検索一覧選択**・音楽DB検索・画像URL取込・ドラッグ＆ドロップ・`Ctrl+V` 貼付に対応
- 最大 `1000×1000`（設定変更可）JPEG 92% へ自動リサイズ

### 外部エンコーダプラグイン ＆ 自動アップデート
- `%APPDATA%\DiscSheet\encoders\` に `lame.exe` / `qaac64.exe` / `opusenc.exe` / `ffmpeg.exe` 等を配置するだけで出力形式を拡張可能
- **GitHub Releases 連携の自動アップデート**: 起動時に最新バージョンを自動確認し、アプリ内からリリースノート確認・ダウンロード・インストーラ起動までワンクリックで更新可能

---

## インストール（Windows 10 / 11 x64）

[Releases ページ](https://github.com/masazero/discsheet/releases/latest) から `DiscSheet_x.x.x_x64-setup.exe`（推奨）または `.msi` をダウンロードして実行してください。

> **Windows SmartScreen の警告について**
> 個人開発・未署名インストーラのため、初回起動時に「Windows によって PC が保護されました」と表示される場合があります。**「詳細情報」→「実行」** をクリックして続行してください。

## 開発・ビルド方法

```powershell
npm install
npm run tauri build
```

## ライセンス

[MIT License](LICENSE) — 同梱の公式 `flac.exe` / `libFLAC.dll` は Xiph.Org Foundation の BSD / GPL ライセンスに従います。
