/**
 * @fileoverview Cloudflare R2（AWS S3 互換 API）専用ファイルアップロード CLI（Bun 組み込み S3 API + TypeScript）。
 * 任意のローカルパスにあるファイルを単一または複数指定して R2 バケットへアップロードする用途のみを提供する。
 * 認証情報は `tools/r2_config.env` から読み込み、秘密値は一切ログ出力しない。
 */

import fs from "node:fs";
import path from "node:path";
import { S3Client } from "bun";

/** 既定の環境設定ファイル相対パス（`tools/r2_cli` から `tools/r2_config.env`）。 */
const DEFAULT_ENV_FILE_PATH = path.resolve(import.meta.dir, "../r2_config.env");

/** マルチパートアップロードの 1 パートあたりサイズ（8 MiB）。 */
const MULTIPART_PART_SIZE_BYTES = 8 * 1024 * 1024;

/** マルチパートアップロードの同時並列数。 */
const MULTIPART_CONCURRENCY = 4;

/** マルチパート送信失敗時の最大リトライ回数。 */
const MAX_PART_RETRIES = 6;

/** 単一 PUT 送信失敗時の一時エラー最大試行回数。 */
const MAX_SINGLE_PUT_RETRIES = 3;

/** 単一 PUT で再試行対象とする一時的な S3 / ネットワークエラーコード。 */
const RETRYABLE_SINGLE_PUT_CODES: ReadonlySet<string> = new Set([
  "InternalError",
  "ServiceUnavailable",
  "SlowDown",
  "RequestTimeout",
  "ECONNRESET",
  "ETIMEDOUT",
  "ConnectionRefused",
  "FailedToOpenSocket",
]);

/** 拡張子と Content-Type の対応表。 */
const CONTENT_TYPE_BY_EXT: Readonly<Record<string, string>> = {
  ".pak": "application/octet-stream",
  ".sig": "application/octet-stream",
  ".bin": "application/octet-stream",
  ".png": "image/png",
  ".webp": "image/webp",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".avif": "image/avif",
  ".json": "application/json; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
};

/** 必須 R2 認証・接続設定。 */
interface R2ConnectionConfig {
  readonly accessKeyId: string;
  readonly secretAccessKey: string;
  readonly endpoint: string;
  readonly bucket: string;
  readonly publicDomain: string;
  readonly hasCfToken: boolean;
}

/** CLI 引数解析結果。 */
interface CliOptions {
  readonly files: string[];
  readonly customKey?: string;
  readonly keyPrefix?: string;
  readonly bucketOverride?: string;
  readonly domainOverride?: string;
  readonly envFilePath: string;
  readonly contentTypeOverride?: string;
  readonly dryRun: boolean;
  readonly showHelp: boolean;
}

/** 単一ファイルのアップロード完了サマリー。 */
interface UploadSummary {
  readonly localPath: string;
  readonly key: string;
  readonly sizeBytes: number;
  readonly contentType: string;
  readonly sha512: string;
  readonly publicUrl: string;
  readonly dryRun: boolean;
}

/**
 * 使い方を標準出力へ表示する。
 */
function printUsage(): void {
  const usage = [
    "DH_Tool_JA Cloudflare R2 アップロード CLI (アップロード専用)",
    "",
    "使用方法:",
    "  bun run index.ts <ファイルパス...> [オプション]",
    "",
    "オプション:",
    "  --key <オブジェクトキー>        単一ファイル時のアップロード先キーを明示指定",
    "  --prefix <プレフィックス>       アップロード先キーの先頭ディレクトリを付与 (例: mods)",
    "  --bucket <バケット名>           バケット名を上書き (既定: r2_config.env の R2_BUCKET)",
    "  --domain <公開ドメイン>         公開 URL 表示用ドメインを上書き (既定: r2_config.env の R2_DOMAIN)",
    "  --content-type <MIME>          Content-Type を明示指定 (既定: 拡張子から自動判定)",
    "  --env <envファイルパス>         r2_config.env のパスを上書き",
    "  --dry-run                      接続設定・SHA-512・送信先キーのみ検証してアップロードを省略",
    "  -h, --help                     このヘルプを表示",
    "",
    "実行例:",
    "  bun run index.ts ../assets/advanced_content/client/paked/totem_spells/DH_TotemSpells_Client_p.pak",
    "  bun run index.ts C:\\path\\to\\Old_Expanse_p.pak C:\\path\\to\\Old_Expanse_p.png",
  ].join("\n");
  console.log(usage);
}

/**
 * コマンドライン引数を解析する。
 * @param argv `Bun.argv.slice(2)` に相当する引数配列
 * @returns 解析済みオプション
 */
function parseCliArgs(argv: readonly string[]): CliOptions {
  const files: string[] = [];
  let customKey: string | undefined;
  let keyPrefix: string | undefined;
  let bucketOverride: string | undefined;
  let domainOverride: string | undefined;
  let envFilePath: string = process.env.R2_CONFIG_ENV?.trim() || DEFAULT_ENV_FILE_PATH;
  let contentTypeOverride: string | undefined;
  let dryRun = false;
  let showHelp = false;

  const takeValue = (index: number, flag: string): string => {
    const val = argv[index + 1];
    if (val === undefined || val.startsWith("-")) {
      throw new Error(`オプション ${flag} に値が指定されていません。`);
    }
    return val;
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === undefined) {
      continue;
    }
    switch (arg) {
      case "-h":
      case "--help":
        showHelp = true;
        break;
      case "--dry-run":
        dryRun = true;
        break;
      case "--key":
        customKey = takeValue(i, arg);
        i += 1;
        break;
      case "--prefix":
        keyPrefix = takeValue(i, arg);
        i += 1;
        break;
      case "--bucket":
        bucketOverride = takeValue(i, arg);
        i += 1;
        break;
      case "--domain":
        domainOverride = takeValue(i, arg);
        i += 1;
        break;
      case "--env":
        envFilePath = path.resolve(takeValue(i, arg));
        i += 1;
        break;
      case "--content-type":
        contentTypeOverride = takeValue(i, arg);
        i += 1;
        break;
      default:
        if (arg.startsWith("-")) {
          throw new Error(`不明なオプションです: ${arg}`);
        }
        files.push(arg);
        break;
    }
  }

  return {
    files,
    customKey,
    keyPrefix,
    bucketOverride,
    domainOverride,
    envFilePath,
    contentTypeOverride,
    dryRun,
    showHelp,
  };
}

/**
 * `.env` 形式のテキストをキー・値マップへ解析する。
 * @param content ファイル本文
 * @returns 環境変数マップ
 */
function parseEnvFile(content: string): Record<string, string> {
  const result: Record<string, string> = {};
  const lines = content.split(/\r?\n/);

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (trimmed.length === 0 || trimmed.startsWith("#")) {
      continue;
    }
    const normalized = trimmed.startsWith("export ") ? trimmed.slice(7).trim() : trimmed;
    const eqIndex = normalized.indexOf("=");
    if (eqIndex <= 0) {
      continue;
    }
    const key = normalized.slice(0, eqIndex).trim();
    let value = normalized.slice(eqIndex + 1).trim();
    if (
      (value.startsWith("\"") && value.endsWith("\"") && value.length >= 2) ||
      (value.startsWith("'") && value.endsWith("'") && value.length >= 2)
    ) {
      value = value.slice(1, -1);
    }
    if (key.length > 0) {
      result[key] = value;
    }
  }
  return result;
}

/**
 * `r2_config.env` と環境変数から R2 接続設定を構築・検証する。
 * @param options CLI オプション
 * @returns 検証済み R2 接続設定
 */
function loadR2Config(options: CliOptions): R2ConnectionConfig {
  if (!fs.existsSync(options.envFilePath)) {
    throw new Error(`設定ファイルが見つかりません: ${options.envFilePath}`);
  }
  const envContent = fs.readFileSync(options.envFilePath, "utf8");
  const fileVars = parseEnvFile(envContent);

  const readVar = (name: string): string =>
    (process.env[name]?.trim() || fileVars[name]?.trim() || "");

  const accessKeyId = readVar("R2_ACCESS_ID");
  const secretAccessKey = readVar("R2_SECRET_KEY");
  const rawEndpoint = readVar("R2_ENDPOINT");
  const cfToken = readVar("R2_CF_TOKEN");

  if (accessKeyId.length === 0) {
    throw new Error("R2_ACCESS_ID が設定されていません。");
  }
  if (secretAccessKey.length === 0) {
    throw new Error("R2_SECRET_KEY が設定されていません。");
  }
  if (rawEndpoint.length === 0) {
    throw new Error("R2_ENDPOINT が設定されていません。");
  }

  let parsedEndpoint: URL;
  try {
    parsedEndpoint = new URL(rawEndpoint);
  } catch {
    throw new Error("R2_ENDPOINT の URL 形式が不正です。");
  }
  if (parsedEndpoint.protocol !== "https:") {
    throw new Error("R2_ENDPOINT は https:// で指定してください。");
  }

  const pathSegments = parsedEndpoint.pathname.split("/").filter((seg) => seg.length > 0);
  const endpointBucket = pathSegments.length === 1 ? pathSegments[0] : undefined;
  const endpointOrigin = parsedEndpoint.origin;

  const bucket =
    options.bucketOverride?.trim() ||
    readVar("R2_BUCKET") ||
    endpointBucket ||
    "";

  const rawDomain =
    options.domainOverride?.trim() ||
    readVar("R2_DOMAIN") ||
    readVar("R2_PUBLIC_DOMAIN");
  const publicDomain = rawDomain
    .replace(/^https?:\/\//i, "")
    .replace(/\/+$/, "");

  if (bucket.length === 0) {
    throw new Error("R2_BUCKET が設定されていません。r2_config.env または --bucket で指定してください。");
  }
  if (publicDomain.length === 0) {
    throw new Error("R2_DOMAIN が設定されていません。r2_config.env または --domain で指定してください。");
  }

  return {
    accessKeyId,
    secretAccessKey,
    endpoint: endpointOrigin,
    bucket,
    publicDomain,
    hasCfToken: cfToken.length > 0,
  };
}

/**
 * 検証済み R2 接続設定から Bun 組み込み `S3Client` を生成する。
 * @param config R2 接続設定
 * @returns 初期化済み `S3Client`
 */
function createR2Client(config: R2ConnectionConfig): S3Client {
  return new S3Client({
    region: "auto",
    endpoint: config.endpoint,
    bucket: config.bucket,
    accessKeyId: config.accessKeyId,
    secretAccessKey: config.secretAccessKey,
    virtualHostedStyle: false,
    partSize: MULTIPART_PART_SIZE_BYTES,
    queueSize: MULTIPART_CONCURRENCY,
    retry: MAX_PART_RETRIES,
  });
}

/**
 * ローカルファイルの拡張子から Content-Type を判定する。
 * @param filePath 対象ファイルパス
 * @param override 明示指定 MIME タイプ
 * @returns Content-Type 文字列
 */
function resolveContentType(filePath: string, override?: string): string {
  if (override !== undefined && override.trim().length > 0) {
    return override.trim();
  }
  const ext = path.extname(filePath).toLowerCase();
  return CONTENT_TYPE_BY_EXT[ext] ?? "application/octet-stream";
}

/**
 * オブジェクトキーを正規化し、先頭スラッシュや不正なパス要素を拒否する。
 * @param localPath ローカルファイルパス
 * @param customKey 単一ファイル時のカスタムキー
 * @param keyPrefix 先頭プレフィックス
 * @returns 正規化済み R2 オブジェクトキー
 */
function buildObjectKey(localPath: string, customKey?: string, keyPrefix?: string): string {
  const baseKey =
    customKey !== undefined && customKey.trim().length > 0
      ? customKey.trim()
      : path.basename(localPath);
  const cleanedPrefix = (keyPrefix ?? "")
    .replace(/\\/g, "/")
    .replace(/^\/+|\/+$/g, "");
  const cleanedBase = baseKey.replace(/\\/g, "/").replace(/^\/+/, "");
  const combined = cleanedPrefix.length > 0 ? `${cleanedPrefix}/${cleanedBase}` : cleanedBase;

  const segments = combined.split("/");
  if (
    combined.length === 0 ||
    segments.some((seg) => seg.length === 0 || seg === "." || seg === "..")
  ) {
    throw new Error(`不正なオブジェクトキーです: ${combined}`);
  }
  return combined;
}

/**
 * ファイルをストリーム読み込みして SHA-512 ハッシュ（小文字 16 進 128 桁）を計算する。
 * @param filePath 対象ローカルファイルパス
 * @returns SHA-512 ハッシュ文字列
 */
async function computeFileSha512(filePath: string): Promise<string> {
  const hasher = new Bun.CryptoHasher("sha512");
  for await (const chunk of Bun.file(filePath).stream()) {
    hasher.update(chunk);
  }
  return hasher.digest("hex");
}

/**
 * バイト数を読みやすい単位表記へ整形する。
 * @param bytes バイト数
 * @returns 整形済みサイズ文字列
 */
function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KiB`;
  }
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  }
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GiB`;
}

/**
 * 転送済みバイト数と開始時刻からスループット表記（例: `12.34 MiB/s`）を整形する。
 * @param bytes 転送済みバイト数
 * @param startedAt 送信開始時刻（ms）
 * @returns 整形済みスループット文字列
 */
function formatThroughput(bytes: number, startedAt: number): string {
  const elapsedSec = Math.max(0.001, (Date.now() - startedAt) / 1000);
  return `${formatBytes(Math.round(bytes / elapsedSec))}/s`;
}

/**
 * 公開ドメインとオブジェクトキーから HTTPS 公開 URL を組み立てる。
 * @param publicDomain 公開ドメイン
 * @param objectKey オブジェクトキー
 * @returns 公開 HTTPS URL
 */
function buildPublicUrl(publicDomain: string, objectKey: string): string {
  const encodedPath = objectKey
    .split("/")
    .map((segment) => encodeURIComponent(segment))
    .join("/");
  return `https://${publicDomain}/${encodedPath}`;
}

/**
 * 例外オブジェクトからエラーコード（存在する場合）を取得する。
 * @param err 捕捉した例外
 * @returns エラーコード文字列または `undefined`
 */
function extractErrorCode(err: unknown): string | undefined {
  if (typeof err === "object" && err !== null && "code" in err && typeof err.code === "string") {
    return err.code;
  }
  return undefined;
}

/**
 * 例外オブジェクトをログ出力向けメッセージへ整形する（秘密情報は含めない）。
 * @param err 捕捉した例外
 * @returns 整形済みメッセージ
 */
function formatErrorMessage(err: unknown): string {
  if (err instanceof Error) {
    const code = extractErrorCode(err);
    return code ? `[${code}] ${err.message}` : err.message;
  }
  return String(err);
}

/**
 * 単一 PUT（8 MiB 以下）を一時エラー時のリトライ付きで送信する。
 * @param client 初期化済み S3 クライアント
 * @param key オブジェクトキー
 * @param resolvedPath 絶対ローカルファイルパス
 * @param contentType Content-Type ヘッダ値
 */
async function uploadViaSinglePut(
  client: S3Client,
  key: string,
  resolvedPath: string,
  contentType: string
): Promise<void> {
  const s3File = client.file(key);
  const body = await Bun.file(resolvedPath).bytes();
  let lastError: unknown;

  for (let attempt = 1; attempt <= MAX_SINGLE_PUT_RETRIES; attempt += 1) {
    try {
      // Uint8Array の単一 PUT は 403 等の恒久エラーを内部リトライしないため、一時エラーのみ本ループで再試行する
      await s3File.write(body, { type: contentType });
      return;
    } catch (err: unknown) {
      lastError = err;
      const code = extractErrorCode(err);
      if (code === undefined || !RETRYABLE_SINGLE_PUT_CODES.has(code) || attempt >= MAX_SINGLE_PUT_RETRIES) {
        throw err;
      }
      const waitMs = attempt * 1500;
      console.warn(
        `  [RETRY] ${key} 送信失敗 (${attempt}/${MAX_SINGLE_PUT_RETRIES}, ${code})、${waitMs}ms 後に再試行します...`
      );
      await Bun.sleep(waitMs);
    }
  }
  throw lastError instanceof Error ? lastError : new Error(String(lastError));
}

/**
 * 大容量ファイル（8 MiB 超）を Bun `S3File.writer` により並列マルチパート送信する。
 * @param client 初期化済み S3 クライアント
 * @param key オブジェクトキー
 * @param resolvedPath 絶対ローカルファイルパス
 * @param sizeBytes ファイルサイズ（バイト）
 * @param contentType Content-Type ヘッダ値
 * @param startedAt 送信開始時刻（ms）
 */
async function uploadViaMultipart(
  client: S3Client,
  key: string,
  resolvedPath: string,
  sizeBytes: number,
  contentType: string,
  startedAt: number
): Promise<void> {
  const totalParts = Math.ceil(sizeBytes / MULTIPART_PART_SIZE_BYTES);
  console.log(
    `  [MULTIPART] 開始: 全 ${totalParts} パート (${formatBytes(MULTIPART_PART_SIZE_BYTES)}/part, 並列 ${MULTIPART_CONCURRENCY})`
  );

  const writer = client.file(key).writer({
    type: contentType,
    partSize: MULTIPART_PART_SIZE_BYTES,
    queueSize: MULTIPART_CONCURRENCY,
    retry: MAX_PART_RETRIES,
  });

  const fd = fs.openSync(resolvedPath, "r");
  let queuedBytes = 0;

  try {
    for (let partIdx = 0; partIdx < totalParts; partIdx += 1) {
      const partNumber = partIdx + 1;
      const offset = partIdx * MULTIPART_PART_SIZE_BYTES;
      const partLen = Math.min(MULTIPART_PART_SIZE_BYTES, sizeBytes - offset);
      const partBuf = Buffer.allocUnsafe(partLen);

      let readTotal = 0;
      while (readTotal < partLen) {
        const n = fs.readSync(fd, partBuf, readTotal, partLen - readTotal, offset + readTotal);
        if (n <= 0) {
          throw new Error(`Part ${partNumber} のファイル読込が途中で終了しました。`);
        }
        readTotal += n;
      }

      const writeResult = writer.write(partBuf);
      if (writeResult instanceof Promise) {
        await writeResult;
      }
      queuedBytes += partLen;

      // 並列キュー（queueSize）を維持しつつバックプレッシャーを掛けてメモリ使用量を抑える
      if (partNumber >= MULTIPART_CONCURRENCY && partNumber < totalParts) {
        await writer.flush();
        const pct = Math.min(99, Math.floor((queuedBytes * 100) / sizeBytes));
        console.log(
          `  進捗: [${partNumber}/${totalParts}] ${pct}% (${formatBytes(queuedBytes)} / ${formatBytes(sizeBytes)}, ${formatThroughput(queuedBytes, startedAt)})`
        );
      }
    }

    // ローカル読込エラー時に不完全なオブジェクトを確定させないため、全パート書込成功後のみ end() を呼ぶ
    await writer.end();
    console.log(
      `  進捗: [${totalParts}/${totalParts}] 100% (${formatBytes(sizeBytes)} / ${formatBytes(sizeBytes)}, ${formatThroughput(sizeBytes, startedAt)})`
    );
  } finally {
    fs.closeSync(fd);
  }
}

/**
 * 単一ファイルを Cloudflare R2 へアップロード（8 MiB 超は Bun 組み込み並列マルチパート）する。
 * 注意: Bun 組み込み `S3Client` はカスタムユーザーメタデータ（`x-amz-meta-*`）に非対応のため、
 * SHA-512 はローカル計算して標準出力サマリーへ表示する（ランチャーは `pak_manifest.json` 側で検証）。
 * @param client 初期化済み S3 クライアント
 * @param config R2 接続設定
 * @param localPath アップロード元ファイルパス
 * @param options CLI オプション
 * @returns アップロード結果サマリー
 */
async function uploadSingleFile(
  client: S3Client,
  config: R2ConnectionConfig,
  localPath: string,
  options: CliOptions
): Promise<UploadSummary> {
  const resolvedPath = path.resolve(localPath);
  if (!fs.existsSync(resolvedPath)) {
    throw new Error(`対象ファイルが存在しません: ${resolvedPath}`);
  }
  const stat = fs.statSync(resolvedPath);
  if (!stat.isFile()) {
    throw new Error(`通常ファイルではありません: ${resolvedPath}`);
  }

  const key = buildObjectKey(resolvedPath, options.customKey, options.keyPrefix);
  const contentType = resolveContentType(resolvedPath, options.contentTypeOverride);
  const publicUrl = buildPublicUrl(config.publicDomain, key);

  console.log(`[HASH] ${key} (${formatBytes(stat.size)}) の SHA-512 を計算中...`);
  const sha512 = await computeFileSha512(resolvedPath);

  if (options.dryRun) {
    console.log(`[DRY-RUN] アップロードをスキップしました: ${key} -> ${publicUrl}`);
    return {
      localPath: resolvedPath,
      key,
      sizeBytes: stat.size,
      contentType,
      sha512,
      publicUrl,
      dryRun: true,
    };
  }

  console.log(`[UPLOAD] ${key} (${formatBytes(stat.size)}, ${contentType}) を送信中...`);
  const startedAt = Date.now();

  if (stat.size <= MULTIPART_PART_SIZE_BYTES) {
    await uploadViaSinglePut(client, key, resolvedPath, contentType);
    console.log(
      `  進捗: 100% (${formatBytes(stat.size)} / ${formatBytes(stat.size)}, ${formatThroughput(stat.size, startedAt)})`
    );
  } else {
    await uploadViaMultipart(client, key, resolvedPath, stat.size, contentType, startedAt);
  }

  const elapsedSec = ((Date.now() - startedAt) / 1000).toFixed(2);
  console.log(`[OK] アップロード完了 (${elapsedSec}s): ${publicUrl}`);

  return {
    localPath: resolvedPath,
    key,
    sizeBytes: stat.size,
    contentType,
    sha512,
    publicUrl,
    dryRun: false,
  };
}

/**
 * CLI エントリーポイント。
 */
async function main(): Promise<void> {
  const options = parseCliArgs(Bun.argv.slice(2));
  if (options.showHelp || options.files.length === 0) {
    printUsage();
    process.exit(options.showHelp ? 0 : 1);
  }

  if (options.customKey !== undefined && options.files.length > 1) {
    throw new Error("--key は単一ファイルアップロード時のみ指定できます。複数ファイルには --prefix を使用してください。");
  }

  const config = loadR2Config(options);
  console.log(
    `[INIT] R2 S3 クライアント準備完了 (bucket=${config.bucket}, domain=${config.publicDomain}, cf_token=${config.hasCfToken ? "present" : "absent"})`
  );

  const client = createR2Client(config);

  const summaries: UploadSummary[] = [];
  for (const fileArg of options.files) {
    const summary = await uploadSingleFile(client, config, fileArg, options);
    summaries.push(summary);
  }

  console.log("\n=== アップロード結果 ===");
  for (const item of summaries) {
    console.log(`- Key         : ${item.key}`);
    console.log(`  Size        : ${item.sizeBytes} B (${formatBytes(item.sizeBytes)})`);
    console.log(`  Content-Type: ${item.contentType}`);
    console.log(`  SHA-512     : ${item.sha512}`);
    console.log(`  Public URL  : ${item.publicUrl}`);
    if (item.dryRun) {
      console.log("  Mode        : DRY-RUN (未送信)");
    }
  }
}

if (import.meta.main) {
  main().catch((err: unknown) => {
    console.error(`[ERROR] ${formatErrorMessage(err)}`);
    process.exit(1);
  });
}
