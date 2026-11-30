# DH_Tool_JA R2 Upload CLI

Cloudflare R2（AWS S3 互換 API）へ任意のローカルファイルをアップロードするための専用 Bun + TypeScript CLI です（削除・バケット操作は含まずアップロード専用）。

## 事前準備

1. `tools/r2_config.env`（`.gitignore` 対象）に以下を設定します。
   - `R2_ACCESS_ID`
   - `R2_SECRET_KEY`
   - `R2_ENDPOINT`
   - `R2_BUCKET`
   - `R2_DOMAIN`
   - `R2_CF_TOKEN`（任意）
2. 依存関係をインストールします。

```bash
cd tools/r2_cli
bun install
```

## 使い方

```bash
# 単一ファイルのアップロード（任意のパスを指定可能）
bun run upload "C:\path\to\DH_TotemSpells_Client_p.pak"

# 複数ファイルをまとめてアップロード（例: .pak と同名プレビュー画像）
bun run upload "C:\path\to\DH_TotemSpells_Client_p.pak" "C:\path\to\DH_TotemSpells_Client_p.png"

# ドライラン（設定・SHA-512・公開 URL のみ検証）
bun run upload "C:\path\to\Old_Expanse_p.pak" --dry-run
```
