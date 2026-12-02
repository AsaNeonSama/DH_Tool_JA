#!/usr/bin/env node
/**
 * クエスト日本語化クライアント PAK ビルダー（Zero-UE / UE 4.26.1 Pak v11）
 *
 * 読み取り専用の `references/` からバニラ日本語 `Game.locres`（無圧縮・無暗号化）を抽出し、
 * バニラ 1,623 件を 100% 保持したまま、クエスト関連の未翻訳 37 キー（タイトル・完了通知・
 * 種別・目標説明・進捗表示）を日本語化して `DH_QuestJa_Client_p.pak` / `.sig` を生成する。
 *
 * 出力先（`assets/advanced_content/client/` 配下）:
 *   - `source/quest_ja/Localization/Game/ja/Game.locres`
 *   - `paked/quest_ja/DH_QuestJa_Client_p.pak`
 *   - `paked/quest_ja/DH_QuestJa_Client_p.sig`
 */

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

// ============================================================================
// 1. 定数・パス・期待ダイジェスト・翻訳テーブル定義
// ============================================================================

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ADVANCED_CONTENT_DIR = path.resolve(__dirname, "..");
const WORKSPACE_ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const REFERENCES_DIR = process.env.DH_REFERENCES_DIR
  ? path.resolve(process.env.DH_REFERENCES_DIR)
  : path.join(WORKSPACE_ROOT, "references");

/** バニラ `ja/Game.locres` 抽出候補（高速なサーバー PAK を優先し、無ければクライアント PAK を参照） */
const VANILLA_PAK_CANDIDATES = [
  path.join(REFERENCES_DIR, "WindowsServer", "DreadHunger", "Content", "Paks", "DreadHunger-WindowsServer.pak"),
  path.join(REFERENCES_DIR, "WindowsClient", "DreadHunger-WindowsNoEditor.pak"),
];

const OFFICIAL_SIG_PATH = path.join(REFERENCES_DIR, "WindowsClient", "DreadHunger-WindowsNoEditor.sig");
const TOTEM_SPELLS_PAK_PATH = path.join(ADVANCED_CONTENT_DIR, "client", "paked", "totem_spells", "DH_TotemSpells_Client_p.pak");

const OUT_SOURCE_DIR = path.join(ADVANCED_CONTENT_DIR, "client", "source", "quest_ja");
const OUT_PAKED_DIR = path.join(ADVANCED_CONTENT_DIR, "client", "paked", "quest_ja");
const OUT_PAK_PATH = path.join(OUT_PAKED_DIR, "DH_QuestJa_Client_p.pak");
const OUT_SIG_PATH = path.join(OUT_PAKED_DIR, "DH_QuestJa_Client_p.sig");

const LOCRES_REL_PATH = "Localization/Game/ja/Game.locres";
const PAK_MOUNT_POINT = "../../../DreadHunger/Content/";
const PAK_MAGIC = 0x5a6f12e1;
const PAK_VERSION_V11 = 11;
const PAK_PATH_HASH_SEED = 0x4448514an;
const COMPRESSION_BLOCK_SIZE = 65536;
const SCAN_CHUNK_SIZE = 32 * 1024 * 1024;
const SCAN_OVERLAP_SIZE = 128;

/** UE4 `FTextLocalizationResource` バイナリマジック（16 バイト） */
const LOCRES_MAGIC = Buffer.from([
  0x0e, 0x14, 0x74, 0x75, 0x67, 0x4a, 0x03, 0xfc,
  0x4a, 0x15, 0x90, 0x9d, 0xc3, 0x37, 0x7f, 0x1b,
]);

/** バニラ `ja/Game.locres` の確定サイズおよび SHA-256（クライアント／サーバー両 PAK で完全一致） */
const EXPECTED_VANILLA_JA_LOCRES_SIZE = 136653;
const EXPECTED_VANILLA_JA_LOCRES_SHA256 = "2500386820129F94B2C5774BEE3C77175362D23E389E7EF17D7FE1067F786EC0";
const EXPECTED_VANILLA_JA_ENTRY_COUNT = 1623;

/** 公式クライアント `.sig` の確定 SHA-256 */
const EXPECTED_OFFICIAL_SIG_SHA256 = "27143AFD8E72B2BF4AD0D14D892F6612B40D3F61B806092106CBB5906935E7BF";

/** CityHash64 定数 */
const CITY_K0 = 0xc3a5c85c97cb3127n;
const CITY_K1 = 0xb492b66fbe98f273n;
const CITY_K2 = 0x9ae16a3b2f90404fn;

/** IEEE CRC32 テーブル（UE4 `FCrc::StrCrc32` 互換） */
const UE_CRC_IEEE = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = i;
  for (let j = 0; j < 8; j++) {
    c = (c & 1) ? ((c >>> 1) ^ 0xedb88320) >>> 0 : (c >>> 1);
  }
  UE_CRC_IEEE[i] = c;
}

/**
 * クエスト関連の日本語翻訳エントリ一覧（`Game` 名前空間・全 37 キー）
 * `srcHash` は `en-US/Game.locres` および `Game.csv` の `FCrc::StrCrc32` と完全一致検証済み。
 * @type {Array<{ns: string, key: string, en: string, ja: string, expectedSrcHash: number}>}
 */
const QUEST_JA_TRANSLATIONS = [
  // クエストタイトル・完了通知（2 件）
  {
    ns: "Game",
    key: "Quest",
    en: "Challenge",
    ja: "クエスト",
    expectedSrcHash: 0x00992dca,
  },
  {
    ns: "Game",
    key: "Quest.Completed",
    en: "Challenge Completed!",
    ja: "クエスト完了！",
    expectedSrcHash: 0x910c67e6,
  },

  // クエスト種別（7 件）
  {
    ns: "Game",
    key: "Quest.Type.Action",
    en: "Action",
    ja: "アクション",
    expectedSrcHash: 0xe80b7345,
  },
  {
    ns: "Game",
    key: "Quest.Type.Build",
    en: "Build",
    ja: "建設",
    expectedSrcHash: 0xd327a021,
  },
  {
    ns: "Game",
    key: "Quest.Type.Contribute",
    en: "Contribute",
    ja: "協力",
    expectedSrcHash: 0x8ce6b319,
  },
  {
    ns: "Game",
    key: "Quest.Type.Craft",
    en: "Craft",
    ja: "クラフト",
    expectedSrcHash: 0x8c6c5ebb,
  },
  {
    ns: "Game",
    key: "Quest.Type.Destroy",
    en: "Destroy",
    ja: "破壊",
    expectedSrcHash: 0x6740906c,
  },
  {
    ns: "Game",
    key: "Quest.Type.Kill",
    en: "Kill",
    ja: "討伐",
    expectedSrcHash: 0xdb513dc4,
  },
  {
    ns: "Game",
    key: "Quest.Type.Loot",
    en: "Loot",
    ja: "略奪",
    expectedSrcHash: 0xd2b718c2,
  },

  // クエスト目標説明（配布時の画面中央ポップアップ本文・全 14 種）
  {
    ns: "Game",
    key: "Quest.Build.Totem.Description",
    en: "Build {RequiredScore} {RequiredScore}|plural(one=totem,other=totems)",
    ja: "トーテムを{RequiredScore}個建設する",
    expectedSrcHash: 0xdfbb6063,
  },
  {
    ns: "Game",
    key: "Quest.ClimbIceWall.Description",
    en: "Climb {RequiredScore} {RequiredScore}|plural(one=ice wall,other=ice walls)",
    ja: "氷壁を{RequiredScore}回登る",
    expectedSrcHash: 0xd18e984e,
  },
  {
    ns: "Game",
    key: "Quest.Contribute.Stew.Description",
    en: "Contribute {RequiredScore} {RequiredScore}|plural(one=ingredient,other=ingredients) to the stew",
    ja: "シチューに材料を{RequiredScore}個投入する",
    expectedSrcHash: 0x4a76523c,
  },
  {
    ns: "Game",
    key: "Quest.Craft.Backpack.Description",
    en: "Craft {RequiredScore} {RequiredScore}|plural(one=backpack,other=backpacks)",
    ja: "バックパックを{RequiredScore}個クラフトする",
    expectedSrcHash: 0xb679a68c,
  },
  {
    ns: "Game",
    key: "Quest.Craft.Stew.Description",
    en: "Cook {RequiredScore} {RequiredScore}|plural(one=stew,other=stews)",
    ja: "シチューを{RequiredScore}回調理する",
    expectedSrcHash: 0x0af0e922,
  },
  {
    ns: "Game",
    key: "Quest.Destroy.Crate.Description",
    en: "Destroy {RequiredScore} {RequiredScore}|plural(one=crate,other=crates)",
    ja: "物資箱を{RequiredScore}個破壊する",
    expectedSrcHash: 0xd82ecc43,
  },
  {
    ns: "Game",
    key: "Quest.Destroy.Totem.Description",
    en: "Destroy {RequiredScore} {RequiredScore}|plural(one=totem,other=totems)",
    ja: "トーテムを{RequiredScore}個破壊する",
    expectedSrcHash: 0x460d86f0,
  },
  {
    ns: "Game",
    key: "Quest.Dig.StrongBox.Description",
    en: "Dig up {RequiredScore} {RequiredScore}|plural(one=strong box,other=strong boxes)",
    ja: "丈夫な箱を{RequiredScore}個掘り起こす",
    expectedSrcHash: 0xb9f412d2,
  },
  {
    ns: "Game",
    key: "Quest.Inject.Heal.Description",
    en: "Heal {RequiredScore} {RequiredScore}|plural(one=crew mate,other=crew mates) with a syringe",
    ja: "注射器でクルー仲間を{RequiredScore}人回復する",
    expectedSrcHash: 0x0678f36e,
  },
  {
    ns: "Game",
    key: "Quest.Inject.Poison.Description",
    en: "Poison {RequiredScore} {RequiredScore}|plural(one=crew mate,other=crew mates) with a syringe",
    ja: "注射器でクルー仲間{RequiredScore}人に毒を盛る",
    expectedSrcHash: 0xe3a06e28,
  },
  {
    ns: "Game",
    key: "Quest.Kill.Rabbit.Description",
    en: "Kill {RequiredScore} {RequiredScore}|plural(one=rabbit,other=rabbits)",
    ja: "ウサギを{RequiredScore}匹倒す",
    expectedSrcHash: 0x74ffb242,
  },
  {
    ns: "Game",
    key: "Quest.Kill.Seal.Description",
    en: "Kill {RequiredScore} {RequiredScore}|plural(one=seal,other=seals)",
    ja: "アザラシを{RequiredScore}頭倒す",
    expectedSrcHash: 0x0cbb5200,
  },
  {
    ns: "Game",
    key: "Quest.Kill.Wolf.Description",
    en: "Kill {RequiredScore} {RequiredScore}|plural(one=wolf,other=wolves)",
    ja: "オオカミを{RequiredScore}頭倒す",
    expectedSrcHash: 0x41effeed,
  },
  {
    ns: "Game",
    key: "Quest.Loot.Skeletons.Description",
    en: "Loot {RequiredScore} {RequiredScore}|plural(one=skeleton,other=skeletons)",
    ja: "骸骨を{RequiredScore}体探索する",
    expectedSrcHash: 0x96836fd1,
  },

  // クエスト進捗テキスト（ESC メニュー `WBP_QuestInfo` 表示用・全 14 種）
  {
    ns: "Game",
    key: "Quest.Build.Totem.Progress",
    en: "Built {CurrentScore} / {RequiredScore} totems",
    ja: "トーテムを建設: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0xa3866099,
  },
  {
    ns: "Game",
    key: "Quest.ClimbIceWall.Progress",
    en: "Climbed {CurrentScore} / {RequiredScore} ice walls",
    ja: "氷壁を登る: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x654c06f0,
  },
  {
    ns: "Game",
    key: "Quest.Contribute.Stew.Progress",
    en: "Contributed {CurrentScore} / {RequiredScore} ingredients to the stew",
    ja: "シチューに材料を投入: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x5b3c4d69,
  },
  {
    ns: "Game",
    key: "Quest.Craft.Backpack.Progress",
    en: "Crafted {CurrentScore} / {RequiredScore} backpacks",
    ja: "バックパックをクラフト: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x12eda3c0,
  },
  {
    ns: "Game",
    key: "Quest.Craft.Stew.Progress",
    en: "Cooked {CurrentScore} / {RequiredScore} stews",
    ja: "シチューを調理: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x910c6b1f,
  },
  {
    ns: "Game",
    key: "Quest.Destroy.Crate.Progress",
    en: "Destroyed {CurrentScore} / {RequiredScore} crates",
    ja: "物資箱を破壊: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x6c8962f8,
  },
  {
    ns: "Game",
    key: "Quest.Destroy.Totem.Progress",
    en: "Destroyed {CurrentScore} / {RequiredScore} totems",
    ja: "トーテムを破壊: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0xac4bde94,
  },
  {
    ns: "Game",
    key: "Quest.Dig.StrongBox.Progress",
    en: "Dug up {CurrentScore} / {RequiredScore} strong boxes",
    ja: "丈夫な箱を掘り起こす: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0xe6a59f10,
  },
  {
    ns: "Game",
    key: "Quest.Inject.Heal.Progress",
    en: "Healed {CurrentScore} / {RequiredScore} crew mates with a syringe",
    ja: "注射器でクルー仲間を回復: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x42ebb531,
  },
  {
    ns: "Game",
    key: "Quest.Inject.Poison.Progress",
    en: "Poisoned {CurrentScore} / {RequiredScore} crew mates with a syringe",
    ja: "注射器でクルー仲間に毒を盛る: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0xcfee69ad,
  },
  {
    ns: "Game",
    key: "Quest.Kill.Rabbit.Progress",
    en: "Killed {CurrentScore} / {RequiredScore} rabbits",
    ja: "ウサギを倒す: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0xa754e676,
  },
  {
    ns: "Game",
    key: "Quest.Kill.Seal.Progress",
    en: "Killed {CurrentScore} / {RequiredScore} seals",
    ja: "アザラシを倒す: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x2dd2a2a3,
  },
  {
    ns: "Game",
    key: "Quest.Kill.Wolf.Progress",
    en: "Killed {CurrentScore} / {RequiredScore} wolves",
    ja: "オオカミを倒す: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x409f556a,
  },
  {
    ns: "Game",
    key: "Quest.Loot.Skeletons.Progress",
    en: "Looted {CurrentScore} / {RequiredScore} skeletons",
    ja: "骸骨を探索: {CurrentScore} / {RequiredScore}",
    expectedSrcHash: 0x9c1977ba,
  },
];

// ============================================================================
// 2. バイナリ読み書き・ハッシュ・LocRes・Pak v11 ヘルパー関数
// ============================================================================

/**
 * リトルエンディアン用バイナリリーダー。
 */
class Reader {
  /**
   * @param {Buffer} buf - 入力バッファ
   * @param {number} [off=0] - 開始オフセット
   */
  constructor(buf, off = 0) {
    this.buf = buf;
    this.off = off;
  }

  /** @returns {number} 符号なし 8 ビット整数 */
  u8() { const v = this.buf.readUInt8(this.off); this.off += 1; return v; }

  /** @returns {number} 符号付き 32 ビット整数 */
  i32() { const v = this.buf.readInt32LE(this.off); this.off += 4; return v; }

  /** @returns {number} 符号なし 32 ビット整数 */
  u32() { const v = this.buf.readUInt32LE(this.off); this.off += 4; return v; }

  /** @returns {bigint} 符号付き 64 ビット整数 */
  i64() { const v = this.buf.readBigInt64LE(this.off); this.off += 8; return v; }

  /** @returns {bigint} 符号なし 64 ビット整数 */
  u64() { const v = this.buf.readBigUInt64LE(this.off); this.off += 8; return v; }

  /**
   * 指定バイト数の部分ビューを読み取る。
   * @param {number} n - バイト数
   * @returns {Buffer} 部分バッファ
   */
  bytes(n) { const v = this.buf.subarray(this.off, this.off + n); this.off += n; return v; }

  /**
   * UE4 形式の `FString` を読み取る（正長は ASCII/UTF-8、負長は UTF-16LE）。
   * @returns {{text: string, isUtf16: boolean}} 復号文字列とエンコーディング種別
   */
  fstrMeta() {
    const len = this.i32();
    if (len === 0) return { text: "", isUtf16: false };
    if (len > 0) {
      return { text: this.bytes(len).subarray(0, len - 1).toString("utf8"), isUtf16: false };
    }
    const chars = -len;
    return { text: this.bytes(chars * 2).subarray(0, (chars - 1) * 2).toString("utf16le"), isUtf16: true };
  }

  /** @returns {string} UE4 形式の `FString` 本文 */
  fstr() {
    return this.fstrMeta().text;
  }
}

/**
 * リトルエンディアン用バイナリライター。
 */
class Writer {
  constructor() {
    /** @type {Buffer[]} */
    this.chunks = [];
    this.length = 0;
  }

  /**
   * バッファを末尾へ追加する。
   * @param {Buffer} buf - 追加バッファ
   */
  push(buf) {
    this.chunks.push(buf);
    this.length += buf.length;
  }

  /** @param {number} v - 符号なし 8 ビット整数 */
  u8(v) { const b = Buffer.allocUnsafe(1); b.writeUInt8(v, 0); this.push(b); }

  /** @param {number} v - 符号付き 32 ビット整数 */
  i32(v) { const b = Buffer.allocUnsafe(4); b.writeInt32LE(v | 0, 0); this.push(b); }

  /** @param {number} v - 符号なし 32 ビット整数 */
  u32(v) { const b = Buffer.allocUnsafe(4); b.writeUInt32LE(v >>> 0, 0); this.push(b); }

  /** @param {number|bigint} v - 符号付き 64 ビット整数 */
  i64(v) { const b = Buffer.allocUnsafe(8); b.writeBigInt64LE(BigInt(v), 0); this.push(b); }

  /** @param {number|bigint} v - 符号なし 64 ビット整数 */
  u64(v) { const b = Buffer.allocUnsafe(8); b.writeBigUInt64LE(BigInt(v), 0); this.push(b); }

  /**
   * ASCII 文字列を UE4 `FString` として書き込む。
   * @param {string} s - ASCII 文字列
   */
  fstrAscii(s) {
    if (s.length === 0) { this.i32(0); return; }
    const raw = Buffer.from(s, "ascii");
    this.i32(raw.length + 1);
    this.push(raw);
    this.u8(0);
  }

  /**
   * ASCII のみなら 1 バイト文字、非 ASCII を含む場合は UTF-16LE（負長）で書き込む。
   * @param {string} s - 文字列
   * @param {boolean} [forceUtf16=false] - UTF-16LE を強制するか
   */
  fstrAuto(s, forceUtf16 = false) {
    if (s.length === 0) { this.i32(0); return; }
    let isAscii = !forceUtf16;
    if (isAscii) {
      for (let i = 0; i < s.length; i++) {
        if (s.charCodeAt(i) > 0x7f) { isAscii = false; break; }
      }
    }
    if (isAscii) {
      this.fstrAscii(s);
    } else {
      const raw = Buffer.from(s + "\0", "utf16le");
      this.i32(-(s.length + 1));
      this.push(raw);
    }
  }

  /** @returns {Buffer} 連結済みバッファ */
  toBuffer() {
    return Buffer.concat(this.chunks, this.length);
  }
}

/**
 * SHA-1 ダイジェスト（生バイト列）を計算する。
 * @param {Buffer} buf - 対象データ
 * @returns {Buffer} 20 バイト SHA-1
 */
function sha1(buf) {
  return crypto.createHash("sha1").update(buf).digest();
}

/**
 * SHA-256 ダイジェスト（大文字 16 進）を計算する。
 * @param {Buffer} buf - 対象データ
 * @returns {string} 64 桁 SHA-256
 */
function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
}

/**
 * SHA-512 ダイジェスト（大文字 16 進）を計算する。
 * @param {Buffer} buf - 対象データ
 * @returns {string} 128 桁 SHA-512
 */
function sha512Hex(buf) {
  return crypto.createHash("sha512").update(buf).digest("hex").toUpperCase();
}

/**
 * 64 ビット符号なし整数へ正規化する。
 * @param {bigint} x - 入力値
 * @returns {bigint} uint64
 */
function u64(x) {
  return BigInt.asUintN(64, x);
}

/**
 * 64 ビット右回転を行う。
 * @param {bigint} val - 値
 * @param {number} shift - 回転ビット数
 * @returns {bigint} 回転後の uint64
 */
function rot64(val, shift) {
  return shift === 0 ? val : u64((val >> BigInt(shift)) | (val << BigInt(64 - shift)));
}

/**
 * CityHash64 用の 64 ビットバイトスワップを行う。
 * @param {bigint} x - 入力 uint64
 * @returns {bigint} スワップ後の uint64
 */
function bswap64(x) {
  const b = Buffer.allocUnsafe(8);
  b.writeBigUInt64LE(u64(x), 0);
  return b.readBigUInt64BE(0);
}

/** @param {bigint} val @returns {bigint} */
function shiftMix(val) {
  return u64(val ^ (val >> 47n));
}

/** @param {bigint} u @param {bigint} v @param {bigint} mul @returns {bigint} */
function hashLen16(u, v, mul) {
  let a = u64((u ^ v) * mul);
  a ^= (a >> 47n);
  let b = u64((v ^ a) * mul);
  b ^= (b >> 47n);
  b = u64(b * mul);
  return b;
}

/** @param {bigint} lo @param {bigint} hi @returns {bigint} */
function hash128to64(lo, hi) {
  const kMul = 0x9ddfea08eb382d69n;
  let a = u64((lo ^ hi) * kMul);
  a ^= (a >> 47n);
  let b = u64((hi ^ a) * kMul);
  b ^= (b >> 47n);
  b = u64(b * kMul);
  return b;
}

/** @param {Buffer} buf @param {number} off @param {bigint} a @param {bigint} b @returns {[bigint, bigint]} */
function weakHashLen32WithSeeds(buf, off, a, b) {
  const w = buf.readBigUInt64LE(off);
  const x = buf.readBigUInt64LE(off + 8);
  const y = buf.readBigUInt64LE(off + 16);
  const z = buf.readBigUInt64LE(off + 24);
  a = u64(a + w);
  b = rot64(u64(b + a + z), 21);
  const c = a;
  a = u64(a + x);
  a = u64(a + y);
  b = u64(b + rot64(a, 44));
  return [u64(a + z), u64(b + c)];
}

/**
 * UE 4.26 互換 CityHash64 を計算する。
 * @param {Buffer} buf - 入力バイト列
 * @returns {bigint} 64 ビットハッシュ値
 */
function cityHash64(buf) {
  let len = buf.length;
  if (len <= 16) {
    if (len >= 8) {
      const mul = u64(CITY_K2 + BigInt(len * 2));
      const a = u64(buf.readBigUInt64LE(0) + CITY_K2);
      const b = buf.readBigUInt64LE(len - 8);
      const c = u64(rot64(b, 37) * mul + a);
      const d = u64((rot64(a, 25) + b) * mul);
      return hashLen16(c, d, mul);
    }
    if (len >= 4) {
      const mul = u64(CITY_K2 + BigInt(len * 2));
      const a = BigInt(buf.readUInt32LE(0));
      return hashLen16(u64(BigInt(len) + (a << 3n)), BigInt(buf.readUInt32LE(len - 4)), mul);
    }
    if (len > 0) {
      const a = buf[0];
      const b = buf[len >> 1];
      const c = buf[len - 1];
      const y = BigInt((a + (b << 8)) >>> 0);
      const z = BigInt((len + (c << 2)) >>> 0);
      return u64(shiftMix(u64(y * CITY_K2) ^ u64(z * CITY_K0)) * CITY_K2);
    }
    return CITY_K2;
  }
  if (len <= 32) {
    const mul = u64(CITY_K2 + BigInt(len * 2));
    const a = u64(buf.readBigUInt64LE(0) * CITY_K1);
    const b = buf.readBigUInt64LE(8);
    const c = u64(buf.readBigUInt64LE(len - 8) * mul);
    const d = u64(buf.readBigUInt64LE(len - 16) * CITY_K2);
    return hashLen16(
      u64(rot64(u64(a + b), 43) + rot64(c, 30) + d),
      u64(a + rot64(u64(b + CITY_K2), 18) + c),
      mul,
    );
  }
  if (len <= 64) {
    const mul = u64(CITY_K2 + BigInt(len * 2));
    let a = u64(buf.readBigUInt64LE(0) * CITY_K2);
    let b = buf.readBigUInt64LE(8);
    const c = buf.readBigUInt64LE(len - 24);
    const d = buf.readBigUInt64LE(len - 32);
    const e = u64(buf.readBigUInt64LE(16) * CITY_K2);
    const f = u64(buf.readBigUInt64LE(24) * 9n);
    const g = buf.readBigUInt64LE(len - 8);
    const h = u64(buf.readBigUInt64LE(len - 16) * mul);
    const u = u64(rot64(u64(a + g), 43) + u64((rot64(b, 30) + c) * 9n));
    const v = u64(((a + g) ^ d) + f + 1n);
    const w = u64(bswap64(u64((u + v) * mul)) + h);
    const x = rot64(u64(e + f), 42) + c;
    const y = u64((bswap64(u64((v + w) * mul)) + g) * mul);
    const z = u64(e + f + c);
    a = u64(bswap64(u64((x + z) * mul + y)) + b);
    b = u64(shiftMix(u64((z + a) * mul + d + h)) * mul);
    return u64(b + x);
  }
  let x = buf.readBigUInt64LE(len - 40);
  let y = u64(buf.readBigUInt64LE(len - 16) + buf.readBigUInt64LE(len - 56));
  let z = hash128to64(u64(buf.readBigUInt64LE(len - 48) + BigInt(len)), buf.readBigUInt64LE(len - 24));
  let v = weakHashLen32WithSeeds(buf, len - 64, BigInt(len), z);
  let w = weakHashLen32WithSeeds(buf, len - 32, u64(y + CITY_K1), x);
  x = u64(x * CITY_K1 + buf.readBigUInt64LE(0));
  let s = 0;
  len = (len - 1) & ~63;
  do {
    x = u64(rot64(u64(x + y + v[0] + buf.readBigUInt64LE(s + 8)), 37) * CITY_K1);
    y = u64(rot64(u64(y + v[1] + buf.readBigUInt64LE(s + 48)), 42) * CITY_K1);
    x ^= w[1];
    y = u64(y + v[0] + buf.readBigUInt64LE(s + 40));
    z = u64(rot64(u64(z + w[0]), 33) * CITY_K1);
    v = weakHashLen32WithSeeds(buf, s, u64(v[1] * CITY_K1), u64(x + w[0]));
    w = weakHashLen32WithSeeds(buf, s + 32, u64(z + w[1]), u64(y + buf.readBigUInt64LE(s + 16)));
    const tmp = z;
    z = x;
    x = tmp;
    s += 64;
    len -= 64;
  } while (len !== 0);
  return hash128to64(
    u64(hash128to64(v[0], w[0]) + shiftMix(y) * CITY_K1 + z),
    u64(hash128to64(v[1], w[1]) + x),
  );
}

/**
 * UE 4.26 LocRes v3 (`Optimized_CityHash64_UTF16`) 用の `FTextKey` 32 ビットハッシュを算出する。
 * @param {string} str - 名前空間またはキー文字列
 * @returns {number} 符号なし 32 ビットハッシュ
 */
function ueTextKeyHashV3(str) {
  if (str.length === 0) return 0;
  const h = cityHash64(Buffer.from(str, "utf16le"));
  const lo = Number(h & 0xffffffffn) >>> 0;
  const hi = Number((h >> 32n) & 0xffffffffn) >>> 0;
  return (lo + Math.imul(hi, 23)) >>> 0;
}

/**
 * UE 4.26 `FCrc::StrCrc32<TCHAR>`（`SourceStringHash`）を算出する。
 * @param {string} str - 原文（英語）文字列
 * @returns {number} 符号なし 32 ビット CRC32
 */
function ueStrCrc32(str) {
  let crc = 0xffffffff;
  for (let i = 0; i < str.length; i++) {
    const ch = str.charCodeAt(i);
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[(crc ^ (ch & 0xff)) & 0xff]) >>> 0;
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[(crc ^ ((ch >>> 8) & 0xff)) & 0xff]) >>> 0;
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[crc & 0xff]) >>> 0;
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[crc & 0xff]) >>> 0;
  }
  return (~crc) >>> 0;
}

/**
 * UE 4.26 Pak v11 PathHashIndex 用の FNV-1a 64 ビットハッシュを算出する。
 * @param {string} str - マウントポイント相対パス
 * @param {bigint} seed - PathHashSeed
 * @returns {bigint} uint64 ハッシュ
 */
function uePakFnv64(str, seed) {
  const fnvOffset = 0xcbf29ce484222325n;
  const fnvPrime = 0x00000100000001b3n;
  const mask64 = 0xffffffffffffffffn;
  let h = (fnvOffset + BigInt(seed)) & mask64;
  const lower = str.toLowerCase();
  for (let i = 0; i < lower.length; i++) {
    const ch = lower.charCodeAt(i);
    h ^= BigInt(ch & 0xff);
    h = (h * fnvPrime) & mask64;
    h ^= BigInt((ch >> 8) & 0xff);
    h = (h * fnvPrime) & mask64;
  }
  return h;
}

/**
 * 読み取り専用のバニラ PAK から無圧縮・無暗号化の `ja/Game.locres` を抽出・検証する。
 * AES 鍵を一切使用せず、LocRes マジック＋FPakEntry SHA-1＋SHA-256 で厳密照合する。
 * @param {string} pakPath - バニラ PAK ファイルパス
 * @returns {Buffer} 検証済みバニラ `ja/Game.locres` バイト列
 */
function extractVanillaJaLocResFromPak(pakPath) {
  const fd = fs.openSync(pakPath, "r");
  try {
    const stat = fs.statSync(pakPath);
    const buf = Buffer.allocUnsafe(SCAN_CHUNK_SIZE + SCAN_OVERLAP_SIZE);
    let pos = 0;
    while (pos < stat.size) {
      const toRead = Math.min(SCAN_CHUNK_SIZE + SCAN_OVERLAP_SIZE, stat.size - pos);
      const bytesRead = fs.readSync(fd, buf, 0, toRead, pos);
      const slice = buf.subarray(0, bytesRead);
      let idx = 0;
      while ((idx = slice.indexOf(LOCRES_MAGIC, idx)) !== -1) {
        if (idx >= SCAN_CHUNK_SIZE && pos + SCAN_CHUNK_SIZE < stat.size) break;
        const absOff = pos + idx;
        if (absOff >= 53 && absOff + EXPECTED_VANILLA_JA_LOCRES_SIZE <= stat.size) {
          const hdr = Buffer.alloc(53);
          fs.readSync(fd, hdr, 0, 53, absOff - 53);
          const uncompSize = Number(hdr.readBigInt64LE(16));
          const compMethod = hdr.readUInt32LE(24);
          const flags = hdr.readUInt8(48);
          if (compMethod === 0 && flags === 0 && uncompSize === EXPECTED_VANILLA_JA_LOCRES_SIZE) {
            const data = Buffer.alloc(uncompSize);
            fs.readSync(fd, data, 0, uncompSize, absOff);
            if (sha1(data).equals(hdr.subarray(28, 48)) && sha256Hex(data) === EXPECTED_VANILLA_JA_LOCRES_SHA256) {
              return data;
            }
          }
        }
        idx += 16;
      }
      pos += SCAN_CHUNK_SIZE;
    }
  } finally {
    fs.closeSync(fd);
  }
  throw new Error(`バニラ ja/Game.locres が見つかりませんでした: ${pakPath}`);
}

/**
 * UE 4.26 `Game.locres`（Version 3）を完全解析する。
 * @param {Buffer} buf - `.locres` バイナリ
 * @returns {{version: number, totalEntries: number, namespaces: Array<{ns: string, nsUtf16: boolean, nsHash: number, keys: Array<{key: string, keyUtf16: boolean, keyHash: number, srcHash: number, strIdx: number}>}>, strings: Array<{text: string, isUtf16: boolean, refCount: number}>}} 解析結果
 */
function parseLocRes(buf) {
  if (buf.length < 25 || !buf.subarray(0, 16).equals(LOCRES_MAGIC)) {
    throw new Error("不正な LocRes マジックヘッダです");
  }
  const r = new Reader(buf, 16);
  const version = r.u8();
  if (version !== 3) {
    throw new Error(`想定外の LocRes バージョンです: ${version}`);
  }
  const strArrayOff = Number(r.i64());
  const indexStartOff = r.off;

  const sr = new Reader(buf, strArrayOff);
  const strCount = sr.i32();
  const strings = [];
  for (let i = 0; i < strCount; i++) {
    const s = sr.fstrMeta();
    const refCount = sr.i32();
    strings.push({ text: s.text, isUtf16: s.isUtf16, refCount });
  }
  if (sr.off !== buf.length) {
    throw new Error(`LocRes 文字列配列末尾に余剰バイトがあります: ${sr.off} != ${buf.length}`);
  }

  r.off = indexStartOff;
  const totalEntries = r.u32();
  const nsCount = r.u32();
  const namespaces = [];
  let countedEntries = 0;
  for (let n = 0; n < nsCount; n++) {
    const nsHash = r.u32();
    const nsMeta = r.fstrMeta();
    const keyCount = r.u32();
    const keys = [];
    for (let k = 0; k < keyCount; k++) {
      const keyHash = r.u32();
      const keyMeta = r.fstrMeta();
      const srcHash = r.u32();
      const strIdx = r.i32();
      if (strIdx < 0 || strIdx >= strings.length) {
        throw new Error(`LocRes 文字列インデックスが範囲外です: ${strIdx}`);
      }
      keys.push({
        key: keyMeta.text,
        keyUtf16: keyMeta.isUtf16,
        keyHash,
        srcHash,
        strIdx,
      });
      countedEntries++;
    }
    namespaces.push({
      ns: nsMeta.text,
      nsUtf16: nsMeta.isUtf16,
      nsHash,
      keys,
    });
  }
  if (r.off !== strArrayOff) {
    throw new Error(`LocRes インデックス終端オフセット不一致: ${r.off} != ${strArrayOff}`);
  }
  if (countedEntries !== totalEntries) {
    throw new Error(`LocRes 総エントリ数不一致: ${countedEntries} != ${totalEntries}`);
  }
  return { version, totalEntries, namespaces, strings };
}

/**
 * 解析済み LocRes 構造体を UE 4.26 Version 3 バイナリへ再シリアライズする。
 * @param {ReturnType<typeof parseLocRes>} parsed - LocRes 構造体
 * @returns {Buffer} 生成された `.locres` バイナリ
 */
function serializeLocRes(parsed) {
  const body = new Writer();
  let totalEntries = 0;
  for (const ns of parsed.namespaces) {
    totalEntries += ns.keys.length;
  }
  body.u32(totalEntries);
  body.u32(parsed.namespaces.length);
  for (const ns of parsed.namespaces) {
    body.u32(ns.nsHash);
    body.fstrAuto(ns.ns, ns.nsUtf16);
    body.u32(ns.keys.length);
    for (const entry of ns.keys) {
      body.u32(entry.keyHash);
      body.fstrAuto(entry.key, entry.keyUtf16);
      body.u32(entry.srcHash);
      body.i32(entry.strIdx);
    }
  }
  const bodyBuf = body.toBuffer();

  const out = new Writer();
  out.push(LOCRES_MAGIC);
  out.u8(parsed.version);
  out.i64(25 + bodyBuf.length);
  out.push(bodyBuf);

  out.i32(parsed.strings.length);
  for (const s of parsed.strings) {
    out.fstrAuto(s.text, s.isUtf16);
    out.i32(s.refCount);
  }
  return out.toBuffer();
}

/**
 * バニラ日本語 LocRes へクエスト翻訳 37 エントリを追記する（既存バニラエントリは一切改変しない）。
 * @param {Buffer} vanillaLocResBuf - バニラ `ja/Game.locres` バイナリ
 * @returns {Buffer} パッチ済み `ja/Game.locres` バイナリ
 */
function patchJaLocResWithQuests(vanillaLocResBuf) {
  const parsed = parseLocRes(vanillaLocResBuf);
  if (parsed.totalEntries !== EXPECTED_VANILLA_JA_ENTRY_COUNT) {
    throw new Error(`バニラ ja エントリ数不一致: ${parsed.totalEntries} != ${EXPECTED_VANILLA_JA_ENTRY_COUNT}`);
  }

  // バニラ無改変のラウンドトリップ一致を事前検証する
  const unmodifiedRoundTrip = serializeLocRes(parsed);
  if (!unmodifiedRoundTrip.equals(vanillaLocResBuf)) {
    throw new Error("LocRes 無改変ラウンドトリップが元バイト列と一致しません");
  }

  // 文字列テーブルの重複排除マップ（既存バニラ文字列があれば再利用して refCount を加算）
  const stringIndexByText = new Map();
  for (let i = 0; i < parsed.strings.length; i++) {
    stringIndexByText.set(parsed.strings[i].text, i);
  }

  const nsMap = new Map();
  for (const nsObj of parsed.namespaces) {
    nsMap.set(nsObj.ns, nsObj);
  }

  for (const item of QUEST_JA_TRANSLATIONS) {
    const computedSrcHash = ueStrCrc32(item.en);
    if (computedSrcHash !== item.expectedSrcHash) {
      throw new Error(
        `SourceStringHash 不一致 (${item.key}): got=0x${computedSrcHash.toString(16)} exp=0x${item.expectedSrcHash.toString(16)}`,
      );
    }

    const nsObj = nsMap.get(item.ns);
    if (!nsObj) {
      throw new Error(`対象名前空間が見つかりません: ${item.ns}`);
    }
    const existing = nsObj.keys.find((k) => k.key === item.key);
    if (existing) {
      throw new Error(`バニラ ja に既に存在するキーです（上書き防止）: ${item.ns}::${item.key}`);
    }

    let strIdx = stringIndexByText.get(item.ja);
    if (strIdx === undefined) {
      strIdx = parsed.strings.length;
      parsed.strings.push({ text: item.ja, isUtf16: false, refCount: 1 });
      stringIndexByText.set(item.ja, strIdx);
    } else {
      parsed.strings[strIdx].refCount += 1;
    }

    nsObj.keys.push({
      key: item.key,
      keyUtf16: false,
      keyHash: ueTextKeyHashV3(item.key),
      srcHash: computedSrcHash,
      strIdx,
    });
    parsed.totalEntries += 1;
  }

  return serializeLocRes(parsed);
}

/**
 * 未暗号化 UE4 Pak v11 ファイルを開いてファイル一覧とメタ情報を読み取る。
 * @param {string} pakPath - `.pak` ファイルパス
 * @returns {{fd: number, mount: string, map: Map<string, {fileOffset: number, uncompressedSize: number, blocks: number, comp: number}>}} Pak ハンドル
 */
function openPak(pakPath) {
  const stat = fs.statSync(pakPath);
  const fd = fs.openSync(pakPath, "r");
  const tailLen = Math.min(512, stat.size);
  const tail = Buffer.alloc(tailLen);
  fs.readSync(fd, tail, 0, tailLen, stat.size - tailLen);
  let mp = -1;
  for (let i = tailLen - 4; i >= 0; i--) {
    if (tail.readUInt32LE(i) === PAK_MAGIC) { mp = i; break; }
  }
  if (mp < 0) throw new Error(`不正な Pak マジックです: ${pakPath}`);
  const idxOff = Number(tail.readBigInt64LE(mp + 8));
  const idxSz = Number(tail.readBigInt64LE(mp + 16));
  const idxBuf = Buffer.alloc(idxSz);
  fs.readSync(fd, idxBuf, 0, idxSz, idxOff);

  const r = new Reader(idxBuf);
  const mount = r.fstr();
  r.i32();
  r.u64();
  if (r.i32()) { r.i64(); r.i64(); r.bytes(20); }
  const hasDir = r.i32();
  const dirOff = hasDir ? Number(r.i64()) : 0;
  const dirSz = hasDir ? Number(r.i64()) : 0;
  if (hasDir) r.bytes(20);
  const encBuf = r.bytes(r.i32());

  const map = new Map();
  const dirBuf = Buffer.alloc(dirSz);
  fs.readSync(fd, dirBuf, 0, dirSz, dirOff);
  const dr = new Reader(dirBuf);
  const dirCount = dr.i32();
  for (let d = 0; d < dirCount; d++) {
    const dn = dr.fstr();
    const fc = dr.i32();
    for (let f = 0; f < fc; f++) {
      const fn = dr.fstr();
      const eo = dr.i32();
      let norm = (dn === "/" ? "" : dn) + fn;
      if (mount.endsWith("/DreadHunger/") && norm.startsWith("Content/")) {
        norm = norm.slice(8);
      }
      const er = new Reader(encBuf, eo);
      const flags = er.u32();
      const comp = (flags >> 23) & 0x3f;
      const blocks = (flags >> 6) & 0xffff;
      if ((flags & 0x3f) === 0x3f) er.u32();
      const fileOffset = Number(((flags >> 31) & 1) ? BigInt(er.u32()) : er.i64());
      const uncompressedSize = Number(((flags >> 30) & 1) ? BigInt(er.u32()) : er.i64());
      map.set(norm, { fileOffset, uncompressedSize, blocks, comp });
    }
  }
  return { fd, mount, map };
}

/**
 * 開いた Pak v11 から指定ファイルを読み出し、Zlib 展開および SHA-1 検証を行う。
 * @param {ReturnType<typeof openPak>} pak - Pak ハンドル
 * @param {string} normPath - 正規化パス
 * @returns {Buffer} 展開済みファイルデータ
 */
function readPakFile(pak, normPath) {
  const meta = pak.map.get(normPath);
  if (!meta) throw new Error(`Pak 内にファイルが存在しません: ${normPath}`);
  const hdrBuf = Buffer.alloc(Math.min(8192, 64 + meta.blocks * 16 + 64));
  fs.readSync(pak.fd, hdrBuf, 0, hdrBuf.length, meta.fileOffset);
  const r = new Reader(hdrBuf);
  r.i64();
  const compSize = Number(r.i64());
  const uncompSize = Number(r.i64());
  const compMethod = r.u32();
  const storedHash = r.bytes(20);
  const ranges = [];
  if (compMethod !== 0) {
    const bc = r.i32();
    for (let i = 0; i < bc; i++) ranges.push([Number(r.i64()), Number(r.i64())]);
  }
  r.u8();
  r.u32();

  if (compMethod === 0) {
    const out = Buffer.alloc(uncompSize);
    fs.readSync(pak.fd, out, 0, uncompSize, meta.fileOffset + r.off);
    if (!sha1(out).equals(storedHash)) throw new Error(`SHA-1 不一致（無圧縮）: ${normPath}`);
    return out;
  }
  const compParts = [];
  const rawParts = [];
  for (const [s, e] of ranges) {
    const c = Buffer.alloc(e - s);
    fs.readSync(pak.fd, c, 0, e - s, meta.fileOffset + s);
    compParts.push(c);
    rawParts.push(zlib.inflateSync(c));
  }
  const allComp = Buffer.concat(compParts);
  if (allComp.length !== compSize || !sha1(allComp).equals(storedHash)) {
    throw new Error(`SHA-1 / 圧縮サイズ不一致: ${normPath}`);
  }
  const out = Buffer.concat(rawParts);
  if (out.length !== uncompSize) throw new Error(`展開後サイズ不一致: ${normPath}`);
  return out;
}

/**
 * UE 4.26.1 互換 Pak v11（無暗号化・Zlib 圧縮）を書き出す。
 * @param {string} outPakPath - 出力 `.pak` パス
 * @param {Map<string, Buffer>} filesMap - 相対パス -> ファイル内容のマップ
 * @param {string} [mountPoint=PAK_MOUNT_POINT] - Pak マウントポイント
 * @returns {Buffer} 書き出した `.pak` 全バイト列
 */
function writePakV11(outPakPath, filesMap, mountPoint = PAK_MOUNT_POINT) {
  const paths = [...filesMap.keys()].sort();
  const dataWriter = new Writer();
  const entryMetas = [];

  for (const relPath of paths) {
    const raw = filesMap.get(relPath);
    const uncompSize = raw.length;
    const fileOffset = dataWriter.length;

    const blockCount = uncompSize === 0 ? 0 : Math.ceil(uncompSize / COMPRESSION_BLOCK_SIZE);
    const compBlocks = [];
    let totalCompSize = 0;
    for (let i = 0; i < blockCount; i++) {
      const slice = raw.subarray(i * COMPRESSION_BLOCK_SIZE, Math.min(uncompSize, (i + 1) * COMPRESSION_BLOCK_SIZE));
      const c = zlib.deflateSync(slice, { level: 6 });
      compBlocks.push(c);
      totalCompSize += c.length;
    }

    const useCompression = blockCount > 0 && totalCompSize < uncompSize;
    const compMethod = useCompression ? 1 : 0;
    const payload = useCompression ? Buffer.concat(compBlocks, totalCompSize) : raw;
    const hash = sha1(payload);
    const blockSizeField = useCompression ? (blockCount > 1 ? COMPRESSION_BLOCK_SIZE : uncompSize) : 0;

    const hdrSize = 8 + 8 + 8 + 4 + 20 + (useCompression ? 4 + blockCount * 16 : 0) + 1 + 4;
    dataWriter.i64(0);
    dataWriter.i64(payload.length);
    dataWriter.i64(uncompSize);
    dataWriter.u32(compMethod);
    dataWriter.push(hash);
    if (useCompression) {
      dataWriter.i32(blockCount);
      let cursor = hdrSize;
      for (const b of compBlocks) {
        dataWriter.i64(cursor);
        cursor += b.length;
        dataWriter.i64(cursor);
      }
    }
    dataWriter.u8(0);
    dataWriter.u32(blockSizeField);
    dataWriter.push(payload);

    entryMetas.push({
      relPath,
      fileOffset,
      uncompSize,
      compSize: payload.length,
      compMethod,
      blockCount: useCompression ? blockCount : 0,
      blockSizeField,
      compBlockSizes: useCompression ? compBlocks.map((b) => b.length) : [],
    });
  }

  const encWriter = new Writer();
  for (const m of entryMetas) {
    m.encodedOffset = encWriter.length;
    const isOffset32 = m.fileOffset <= 0x7fffffff;
    const isUncomp32 = m.uncompSize <= 0x7fffffff;
    const isComp32 = m.compSize <= 0x7fffffff;
    const blkBits = m.compMethod !== 0 ? Math.min(0x3e, m.blockSizeField >>> 11) : 0;

    const flags =
      ((isOffset32 ? 1 : 0) << 31) |
      ((isUncomp32 ? 1 : 0) << 30) |
      ((isComp32 ? 1 : 0) << 29) |
      ((m.compMethod & 0x3f) << 23) |
      ((m.blockCount & 0xffff) << 6) |
      (blkBits & 0x3f);

    encWriter.u32(flags >>> 0);
    if (isOffset32) encWriter.u32(m.fileOffset); else encWriter.i64(m.fileOffset);
    if (isUncomp32) encWriter.u32(m.uncompSize); else encWriter.i64(m.uncompSize);
    if (m.compMethod !== 0) {
      if (isComp32) encWriter.u32(m.compSize); else encWriter.i64(m.compSize);
      if (m.blockCount > 1) {
        for (const bs of m.compBlockSizes) encWriter.u32(bs);
      }
    }
  }
  const encodedEntriesBuf = encWriter.toBuffer();

  const phWriter = new Writer();
  phWriter.i32(entryMetas.length);
  for (const m of entryMetas) {
    phWriter.u64(uePakFnv64(m.relPath, PAK_PATH_HASH_SEED));
    phWriter.i32(m.encodedOffset);
  }
  phWriter.i32(0);
  const pathHashBuf = phWriter.toBuffer();

  const dirGroups = new Map();
  for (const m of entryMetas) {
    const slash = m.relPath.lastIndexOf("/");
    const dirName = slash < 0 ? "/" : m.relPath.slice(0, slash + 1);
    const fileName = slash < 0 ? m.relPath : m.relPath.slice(slash + 1);
    if (!dirGroups.has(dirName)) dirGroups.set(dirName, []);
    dirGroups.get(dirName).push({ fileName, encodedOffset: m.encodedOffset });
  }
  const dirWriter = new Writer();
  dirWriter.i32(dirGroups.size);
  for (const [dirName, items] of dirGroups.entries()) {
    dirWriter.fstrAscii(dirName);
    dirWriter.i32(items.length);
    for (const it of items) {
      dirWriter.fstrAscii(it.fileName);
      dirWriter.i32(it.encodedOffset);
    }
  }
  const fullDirBuf = dirWriter.toBuffer();

  const primaryPrefix = new Writer();
  primaryPrefix.fstrAscii(mountPoint);
  primaryPrefix.i32(entryMetas.length);
  primaryPrefix.u64(PAK_PATH_HASH_SEED);
  const primaryIndexOffset = dataWriter.length;
  const primaryIndexSize = primaryPrefix.length + 40 + 40 + 4 + encodedEntriesBuf.length + 4;
  const pathHashOffset = primaryIndexOffset + primaryIndexSize;
  const fullDirOffset = pathHashOffset + pathHashBuf.length;

  const primaryWriter = new Writer();
  primaryWriter.push(primaryPrefix.toBuffer());
  primaryWriter.i32(1);
  primaryWriter.i64(pathHashOffset);
  primaryWriter.i64(pathHashBuf.length);
  primaryWriter.push(sha1(pathHashBuf));
  primaryWriter.i32(1);
  primaryWriter.i64(fullDirOffset);
  primaryWriter.i64(fullDirBuf.length);
  primaryWriter.push(sha1(fullDirBuf));
  primaryWriter.i32(encodedEntriesBuf.length);
  primaryWriter.push(encodedEntriesBuf);
  primaryWriter.i32(0);
  const primaryIndexBuf = primaryWriter.toBuffer();

  const footerWriter = new Writer();
  footerWriter.push(Buffer.alloc(16, 0));
  footerWriter.u8(0);
  footerWriter.u32(PAK_MAGIC);
  footerWriter.i32(PAK_VERSION_V11);
  footerWriter.i64(primaryIndexOffset);
  footerWriter.i64(primaryIndexBuf.length);
  footerWriter.push(sha1(primaryIndexBuf));
  const compSlots = Buffer.alloc(5 * 32, 0);
  Buffer.from("Zlib", "ascii").copy(compSlots, 0);
  footerWriter.push(compSlots);
  const footerBuf = footerWriter.toBuffer();

  const fullPak = Buffer.concat([dataWriter.toBuffer(), primaryIndexBuf, pathHashBuf, fullDirBuf, footerBuf]);
  fs.mkdirSync(path.dirname(outPakPath), { recursive: true });
  fs.writeFileSync(outPakPath, fullPak);
  return fullPak;
}

/**
 * 生成した PAK と LocRes をアンパック再解析し、バニラ全件保持・37 件追加・競合ゼロを検証する。
 * @param {Buffer} vanillaLocResBuf - 元バニラ `ja/Game.locres`
 * @param {Buffer} expectedPatchedBuf - 期待するパッチ済み `ja/Game.locres`
 */
function verifyBuiltPak(vanillaLocResBuf, expectedPatchedBuf) {
  const pak = openPak(OUT_PAK_PATH);
  let unpackedLocRes;
  try {
    if (pak.mount !== PAK_MOUNT_POINT) {
      throw new Error(`マウントポイント不一致: ${pak.mount}`);
    }
    if (pak.map.size !== 1 || !pak.map.has(LOCRES_REL_PATH)) {
      throw new Error(`想定外の Pak エントリ構成です: ${[...pak.map.keys()].join(", ")}`);
    }
    unpackedLocRes = readPakFile(pak, LOCRES_REL_PATH);
  } finally {
    fs.closeSync(pak.fd);
  }

  if (!unpackedLocRes.equals(expectedPatchedBuf)) {
    throw new Error("Pak アンパック結果がソース Game.locres とバイト一致しません");
  }

  const orig = parseLocRes(vanillaLocResBuf);
  const patched = parseLocRes(unpackedLocRes);

  // バニラ全エントリの完全保持を検証
  const origMap = new Map();
  for (const ns of orig.namespaces) {
    for (const k of ns.keys) {
      origMap.set(`${ns.ns}::${k.key}`, {
        nsHash: ns.nsHash,
        keyHash: k.keyHash,
        srcHash: k.srcHash,
        text: orig.strings[k.strIdx].text,
      });
    }
  }
  const patchedMap = new Map();
  const actualRefCounts = new Array(patched.strings.length).fill(0);
  for (const ns of patched.namespaces) {
    if (ns.nsHash !== ueTextKeyHashV3(ns.ns)) {
      throw new Error(`名前空間ハッシュ不一致: ${ns.ns}`);
    }
    for (const k of ns.keys) {
      if (k.keyHash !== ueTextKeyHashV3(k.key)) {
        throw new Error(`キーハッシュ不一致: ${ns.ns}::${k.key}`);
      }
      actualRefCounts[k.strIdx] += 1;
      patchedMap.set(`${ns.ns}::${k.key}`, {
        nsHash: ns.nsHash,
        keyHash: k.keyHash,
        srcHash: k.srcHash,
        text: patched.strings[k.strIdx].text,
      });
    }
  }

  for (let i = 0; i < patched.strings.length; i++) {
    if (actualRefCounts[i] !== patched.strings[i].refCount) {
      throw new Error(`文字列参照カウント不一致 idx=${i}: actual=${actualRefCounts[i]} stored=${patched.strings[i].refCount}`);
    }
  }

  for (const [fullKey, o] of origMap.entries()) {
    const p = patchedMap.get(fullKey);
    if (!p || p.nsHash !== o.nsHash || p.keyHash !== o.keyHash || p.srcHash !== o.srcHash || p.text !== o.text) {
      throw new Error(`バニラ ja エントリが欠損または改変されています: ${fullKey}`);
    }
  }

  // 新規 37 件を検証
  for (const item of QUEST_JA_TRANSLATIONS) {
    const fullKey = `${item.ns}::${item.key}`;
    const p = patchedMap.get(fullKey);
    if (!p || p.srcHash !== item.expectedSrcHash || p.text !== item.ja) {
      throw new Error(`クエスト翻訳エントリ検証失敗: ${fullKey}`);
    }
  }

  if (patchedMap.size !== origMap.size + QUEST_JA_TRANSLATIONS.length) {
    throw new Error(`総エントリ数不一致: ${patchedMap.size} != ${origMap.size + QUEST_JA_TRANSLATIONS.length}`);
  }

  // DH_TotemSpells_Client_p.pak とのパス競合ゼロを確認
  if (fs.existsSync(TOTEM_SPELLS_PAK_PATH)) {
    const totemPak = openPak(TOTEM_SPELLS_PAK_PATH);
    try {
      if (totemPak.map.has(LOCRES_REL_PATH)) {
        throw new Error(`DH_TotemSpells_Client_p.pak とパス競合が発生しています: ${LOCRES_REL_PATH}`);
      }
    } finally {
      fs.closeSync(totemPak.fd);
    }
  }

  return {
    vanillaEntries: origMap.size,
    addedEntries: QUEST_JA_TRANSLATIONS.length,
    totalEntries: patchedMap.size,
    totalStrings: patched.strings.length,
  };
}

// ============================================================================
// 3. メインビルド実行
// ============================================================================

/**
 * バニラ日本語 LocRes を抽出・パッチし、ソース出力・PAK/SIG 生成・検証を実行する。
 */
function main() {
  const vanillaPakPath = VANILLA_PAK_CANDIDATES.find((p) => fs.existsSync(p));
  if (!vanillaPakPath) {
    throw new Error(`バニラ参照 PAK が見つかりません: ${VANILLA_PAK_CANDIDATES.join(" / ")}`);
  }
  if (!fs.existsSync(OFFICIAL_SIG_PATH)) {
    throw new Error(`公式クライアント .sig が見つかりません: ${OFFICIAL_SIG_PATH}`);
  }

  const sigBuf = fs.readFileSync(OFFICIAL_SIG_PATH);
  const sigSha256 = sha256Hex(sigBuf);
  if (sigSha256 !== EXPECTED_OFFICIAL_SIG_SHA256) {
    throw new Error(`公式 .sig の SHA-256 が一致しません: ${sigSha256}`);
  }

  console.log(`バニラ PAK から ja/Game.locres を抽出中: ${path.relative(WORKSPACE_ROOT, vanillaPakPath)}`);
  const vanillaJaLocRes = extractVanillaJaLocResFromPak(vanillaPakPath);
  const patchedJaLocRes = patchJaLocResWithQuests(vanillaJaLocRes);

  // ソース出力（TRANSLATION_MANIFEST.md 等を消さないよう対象ファイルのみ書き込み）
  const outSourceLocRes = path.join(OUT_SOURCE_DIR, ...LOCRES_REL_PATH.split("/"));
  fs.mkdirSync(path.dirname(outSourceLocRes), { recursive: true });
  fs.writeFileSync(outSourceLocRes, patchedJaLocRes);

  // Pak v11 + 公式 .sig 生成
  const pakFiles = new Map([[LOCRES_REL_PATH, patchedJaLocRes]]);
  const pakBuf = writePakV11(OUT_PAK_PATH, pakFiles, PAK_MOUNT_POINT);
  fs.mkdirSync(OUT_PAKED_DIR, { recursive: true });
  fs.writeFileSync(OUT_SIG_PATH, sigBuf);

  // アンパック・再解析・競合ゼロ検証
  const summary = verifyBuiltPak(vanillaJaLocRes, patchedJaLocRes);

  console.log("\n=== クエスト日本語化 PAK ビルド＆検証完了 ===");
  console.log(`ソース LocRes : ${path.relative(WORKSPACE_ROOT, outSourceLocRes)} (${patchedJaLocRes.length} B, SHA-256: ${sha256Hex(patchedJaLocRes)})`);
  console.log(`エントリ数    : バニラ ${summary.vanillaEntries} + クエスト追加 ${summary.addedEntries} = 合計 ${summary.totalEntries} 件（ユニーク文字列 ${summary.totalStrings} 件）`);
  console.log(`出力 PAK      : ${path.relative(WORKSPACE_ROOT, OUT_PAK_PATH)} (${pakBuf.length} B)`);
  console.log(`  SHA-256     : ${sha256Hex(pakBuf)}`);
  console.log(`  SHA-512     : ${sha512Hex(pakBuf)}`);
  console.log(`出力 SIG      : ${path.relative(WORKSPACE_ROOT, OUT_SIG_PATH)} (${sigBuf.length} B, SHA-256: ${sigSha256})`);
  console.log("競合検査      : DH_TotemSpells_Client_p.pak との重複パス 0 件");
}

main();
