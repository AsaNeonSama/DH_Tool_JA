# DH_Tool_JA R2 Upload CLI

Cloudflare R2（AWS S3 互換 API）へ任意のローカルファイルをアップロードするための専用 Bun + TypeScript CLI です（削除・バケット操作は含まずアップロード専用）。  
Bun 組み込みの `S3Client`（`import { S3Client } from "bun"`）を使用しており、実行時の外部 npm 依存はありません（8 MiB 超は 8 MiB/part・並列 4・最大 6 リトライで自動マルチパート送信）。

## 事前準備

1. `tools/r2_config.env`（`.gitignore` 対象）に以下を設定します（`R2_CONFIG_ENV` または `--env` でパス上書き可）。
   - `R2_ACCESS_ID`
   - `R2_SECRET_KEY`
   - `R2_ENDPOINT`（`https://` 必須）
   - `R2_BUCKET`
   - `R2_DOMAIN`（`R2_PUBLIC_DOMAIN` フォールバック対応）
   - `R2_CF_TOKEN`（任意）
2. 型チェックを行う場合のみ開発依存をインストールします（アップロード実行自体は `bun` 単体で動作）。

```bash
cd tools/r2_cli
bun install
```

## 使い方

```bash
# tools/ からディレクトリ指定で直接実行（既定 env は自動解決）
bun .\r2_cli\ ".\assets\advanced_content\client\paked\totem_spells\DH_TotemSpells_Client_p.pak"

# 単一ファイルのアップロード（任意のパスを指定可能）
bun run index.ts "C:\path\to\DH_TotemSpells_Client_p.pak"

# 複数ファイルをまとめてアップロード（例: .pak と同名プレビュー画像）
bun run index.ts "C:\path\to\DH_TotemSpells_Client_p.pak" "C:\path\to\DH_TotemSpells_Client_p.png"

# ドライラン（設定・SHA-512・公開 URL のみ検証）
bun run index.ts "C:\path\to\Old_Expanse_p.pak" --dry-run

# package.json の upload スクリプト経由でも実行可能
bun run upload "C:\path\to\DH_TotemSpells_Client_p.pak"

# TypeScript 型チェック
bun run typecheck
```

## 補足

- SHA-512 ハッシュはローカルでストリーム計算し、`pak_manifest.json` 更新用として標準出力サマリーに表示します。Bun 組み込み `S3Client` はカスタムメタデータヘッダ（`x-amz-meta-sha512`）を送出しないため、オブジェクト側メタデータは付与されません（クライアントランチャーは `pak_manifest.json` の `sha512` のみを検証します）。
