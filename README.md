# DiscSheet — Windows 11 FLAC CD Ripper & Tag Workbench

モダンな Windows 10/11 向け **FLAC 1.5.0 CDリッパー ＆ SuperTagEditor 代替タグエディタ** です。

## 主な機能
- **CDリッピングモード**
  - Win32 ネイティブ光学ドライブ読込（TOC取得・セキュアCDDA読取・AccurateRip ドライブオフセット自動校正・完了時自動イジェクト）
  - 複数CDDB並列照合（**MusicBrainz + Cover Art Archive** / **freedb日本語** / **GnuDB**）＋ **iTunes JP / 規格品番手動検索**
  - 公式 **FLAC 1.5.0**（`-8 --verify -j 8` マルチスレッド）標準同梱
  - **CUEシート (.cue)**・**AccurateRip v2 検証ログ (.log)**・**folder.jpg** 自動出力
- **フォルダタグ編集モード（SuperTagEditor 代替）**
  - 既存の `.flac` / `.mp3` / `.m4a` / `.opus` / `.ogg` / `.wav` フォルダを再帰読込
  - Excelライクなスプレッドシート操作（矢印移動・範囲選択・オートフィル・Undo/Redo・一括置換・Excelからの `Ctrl+C`/`Ctrl+V` コピペ・全角→半角・連番）
  - 実ファイル未保存/保存済みの明確な視覚表示（左端アンバー縦線・差分ツールチップ・行単位破棄・`Ctrl+S` 一括書込）
  - **Sortタグ**（`ARTISTSORT` / `ALBUMSORT` / `TITLESORT`）・**ファイル名 ⇔ タグ相互変換**・**簡易試聴プレイヤー**
- **ジャケット最適化**
  - Cover Art Archive / iTunes JP 検索、ドラッグ＆ドロップ、`Ctrl+V` クリップボード貼付、最大 `1000×1000` JPEG 92% 自動リサイズ
- **外部エンコーダプラグイン**
  - `%APPDATA%\DiscSheet\encoders\` に `opusenc.exe` / `qaac64.exe` / `lame.exe` / `ffmpeg.exe` を配置するだけで出力形式を拡張可能

## ビルド方法（Windows）
```powershell
npm install
npm run tauri build
```
生成先：`src-tauri\target\release\bundle\nsis\DiscSheet_0.1.0_x64-setup.exe`
