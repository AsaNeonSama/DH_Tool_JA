#!/usr/bin/env node
/**
 * Zero-UE Dread Hunger Spell-Only Extractor, Japanese Localizer & UE4 Pak v11 Builder
 *
 * Strictly READ-ONLY against `references/` (override via `DH_REFERENCES_DIR`);
 * writes into `assets/advanced_content/client/`:
 *   - `assets/advanced_content/client/source/totem_spells/...` (exact 1:1 unpacked client files)
 *   - `assets/advanced_content/client/paked/totem_spells/DH_TotemSpells_Client_p.pak` (+ `.sig`)
 *
 * Extracted 5 complete spells (Wendigo / TS_Appearing & unfinished SkulkMode stubs excluded):
 *   1. TS_BombMice    -> 爆弾ネズミ     (server-complete BP_SummonedMice 4162B + DT_BombMice preserved)
 *   2. TS_BoomShip    -> 船体爆破       (complete 1790B Blueprint)
 *   3. TS_Teleport    -> テレポート     (server-complete 6562B Blueprint + Spirit Walk VFX in JS)
 *   4. TS_Intimidate  -> 威嚇           (240s CD, Duration 5/10/15s, forced empty-hand AoE in JS)
 *   5. TS_Transfer    -> エネルギー譲渡  (90s CD, tier energy transfer to thrall ally in JS)
 *
 * Also adds Japanese Thrall Quick-Chat message (#8) into:
 *   - `Blueprints/UI/HUD/ThrallMessaging/DT_ThrallMessages.{uasset,uexp}`
 *     Short: "エネルギー要請" / Long: "エネルギーを分け与えてくれ！"
 */

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ADVANCED_CONTENT_DIR = path.resolve(__dirname, "..");
const WORKSPACE_ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const REFERENCES_DIR = process.env.DH_REFERENCES_DIR
  ? path.resolve(process.env.DH_REFERENCES_DIR)
  : path.join(WORKSPACE_ROOT, "references");

const CLI_PAK_PATH = path.join(REFERENCES_DIR, "mod_pak", "client", "Te_TotemMod_Client_p.pak");
const SRV_PAK_PATH = path.join(REFERENCES_DIR, "mod_pak", "server", "Mod_Server_V1.0.7_p.pak");
const OFFICIAL_SIG_PATH = path.join(REFERENCES_DIR, "WindowsClient", "DreadHunger-WindowsNoEditor.sig");

const OUT_CLIENT_UNPACKED_DIR = path.join(ADVANCED_CONTENT_DIR, "client", "source", "totem_spells");
const OUT_CLIENT_PAKED_DIR = path.join(ADVANCED_CONTENT_DIR, "client", "paked", "totem_spells");
const OUT_CLIENT_PAK = path.join(OUT_CLIENT_PAKED_DIR, "DH_TotemSpells_Client_p.pak");
const OUT_CLIENT_SIG = path.join(OUT_CLIENT_PAKED_DIR, "DH_TotemSpells_Client_p.sig");
const TRANSFER_SFX_OGG_PATH = path.join(__dirname, "assets", "Transfer_cast.ogg");

const PAK_MAGIC = 0x5a6f12e1;
const PAK_VERSION_V11 = 11;
const COMPRESSION_BLOCK_SIZE = 65536;

// Japanese localization + balance + targeting/audio edits per spell (Client .pak CDOs;
// server runs pure-JS Option C synthetic UClasses with identical CDO settings!)
const SPELL_CDO_PATCHES = {
  "Mods/TotemSpells/Teleport/TS_Teleport": {
    friendlyName: "テレポート",
    description: "指定したトーテムの位置へ瞬間移動する",
    keyPrefix: "DHJP_TELEPORT",
  },
  "Mods/TotemSpells/BombMice/TS_BombMice": {
    friendlyName: "爆弾ネズミ",
    description: "近づくと爆発するネズミの群れを召喚する",
    keyPrefix: "DHJP_BOMBMICE",
  },
  "Mods/TotemSpells/BoomShip/TS_BoomShip": {
    friendlyName: "船体爆破",
    description: "船の周囲に爆発を起こし船体に損傷を与える",
    keyPrefix: "DHJP_BOOMSHIP",
    onlineCode: "BoomShip",
  },
  "Mods/TotemSpells/Intimidate/TS_Intimidate": {
    friendlyName: "威嚇",
    description: "周囲の船員を恐怖させ、一定時間アイテムを持てなくする",
    keyPrefix: "DHJP_INTIMIDATE",
    cooldownTime: 240.0,
    targetingType: "ESpellTargetingStyle::STS_CASTER",
    removeValidCastingTargets: true,
    durationMap: {
      "ETotemSpellTiers::TST_ZERO": 0.0,
      "ETotemSpellTiers::TST_ONE": 5.0,
      "ETotemSpellTiers::TST_TWO": 10.0,
      "ETotemSpellTiers::TST_THREE": 15.0,
    },
  },
  "Mods/TotemSpells/Transfer/TS_Transfer": {
    friendlyName: "エネルギー譲渡",
    description: "自身のエネルギーを段階に応じて指定した仲間の傀儡へ分け与える",
    keyPrefix: "DHJP_TRANSFER",
    cooldownTime: 90.0,
    targetingType: "ESpellTargetingStyle::STS_TARGET",
    validCastingTargetsImportName: "DH_HumanCharacter",
    boolOverrides: {
      bAllowCorpseTargets: 0,
      bAllowDoppelgangerTargets: 0,
    },
    durationMap: {
      "ETotemSpellTiers::TST_ZERO": 0.0,
      "ETotemSpellTiers::TST_ONE": 2.5,
      "ETotemSpellTiers::TST_TWO": 2.5,
      "ETotemSpellTiers::TST_THREE": 2.5,
    },
  },
};

// Vanilla 7 StringTable entries + 8th Japanese Thrall quick-chat message
const THRALL_MESSAGES_ENTRIES = [
  { kind: "table", shortKey: "Attack", longKey: "ItIsTimeToAttack" },
  { kind: "table", shortKey: "Run", longKey: "RunAwayAndHide" },
  { kind: "table", shortKey: "BlendIn", longKey: "BlendInWithTheCrew" },
  { kind: "table", shortKey: "ComeHere", longKey: "ComeToMe" },
  { kind: "table", shortKey: "Help", longKey: "INeedYourHelp" },
  { kind: "table", shortKey: "Yes", longKey: "Yes" },
  { kind: "table", shortKey: "No", longKey: "No" },
  {
    kind: "base",
    shortKey: "DHJP_THRALL_MSG_TRANSFER_SHORT",
    shortText: "エネルギー要請",
    longKey: "DHJP_THRALL_MSG_TRANSFER_LONG",
    longText: "エネルギーを分け与えてくれ！",
  },
];

// ============================================================================
// Binary Reader / Writer Helpers
// ============================================================================

class Reader {
  constructor(buf, off = 0) {
    this.buf = buf;
    this.off = off;
  }
  u8() { const v = this.buf.readUInt8(this.off); this.off += 1; return v; }
  u16() { const v = this.buf.readUInt16LE(this.off); this.off += 2; return v; }
  i32() { const v = this.buf.readInt32LE(this.off); this.off += 4; return v; }
  u32() { const v = this.buf.readUInt32LE(this.off); this.off += 4; return v; }
  f32() { const v = this.buf.readFloatLE(this.off); this.off += 4; return v; }
  i64() { const v = this.buf.readBigInt64LE(this.off); this.off += 8; return v; }
  u64() { const v = this.buf.readBigUInt64LE(this.off); this.off += 8; return v; }
  bytes(n) { const v = this.buf.subarray(this.off, this.off + n); this.off += n; return v; }
  fstr() {
    const len = this.i32();
    if (len === 0) return "";
    if (len > 0) return this.bytes(len).subarray(0, len - 1).toString("utf8");
    const chars = -len;
    return this.bytes(chars * 2).subarray(0, (chars - 1) * 2).toString("utf16le");
  }
}

class Writer {
  constructor() {
    this.chunks = [];
    this.length = 0;
  }
  push(buf) {
    this.chunks.push(buf);
    this.length += buf.length;
  }
  u8(v) { const b = Buffer.allocUnsafe(1); b.writeUInt8(v, 0); this.push(b); }
  i8(v) { const b = Buffer.allocUnsafe(1); b.writeInt8(v, 0); this.push(b); }
  u16(v) { const b = Buffer.allocUnsafe(2); b.writeUInt16LE(v & 0xffff, 0); this.push(b); }
  i32(v) { const b = Buffer.allocUnsafe(4); b.writeInt32LE(v | 0, 0); this.push(b); }
  u32(v) { const b = Buffer.allocUnsafe(4); b.writeUInt32LE(v >>> 0, 0); this.push(b); }
  f32(v) { const b = Buffer.allocUnsafe(4); b.writeFloatLE(v, 0); this.push(b); }
  i64(v) { const b = Buffer.allocUnsafe(8); b.writeBigInt64LE(BigInt(v), 0); this.push(b); }
  u64(v) { const b = Buffer.allocUnsafe(8); b.writeBigUInt64LE(BigInt(v), 0); this.push(b); }
  fstrAscii(s) {
    if (s.length === 0) { this.i32(0); return; }
    const raw = Buffer.from(s, "utf8");
    this.i32(raw.length + 1);
    this.push(raw);
    this.u8(0);
  }
  fstrAuto(s) {
    if (s.length === 0) { this.i32(0); return; }
    let isAscii = true;
    for (let i = 0; i < s.length; i++) {
      if (s.charCodeAt(i) > 0x7f) { isAscii = false; break; }
    }
    if (isAscii) {
      this.fstrAscii(s);
    } else {
      const raw = Buffer.from(s + "\0", "utf16le");
      this.i32(-(s.length + 1));
      this.push(raw);
    }
  }
  toBuffer() {
    return Buffer.concat(this.chunks, this.length);
  }
}

// ============================================================================
// UE 4.26 Hash Algorithms (Verified 100% against Dread Hunger assets & paks)
// ============================================================================

const UE_CRC_DEPRECATED = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = (i << 24) >>> 0;
  for (let j = 0; j < 8; j++) c = (c & 0x80000000) ? (((c << 1) ^ 0x04c11db7) >>> 0) : ((c << 1) >>> 0);
  UE_CRC_DEPRECATED[i] = c;
}

const UE_CRC_IEEE = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = i;
  for (let j = 0; j < 8; j++) c = (c & 1) ? ((c >>> 1) ^ 0xedb88320) >>> 0 : (c >>> 1);
  UE_CRC_IEEE[i] = c;
}

function ueFNameNonCaseHash(str) {
  let hash = 0;
  for (let i = 0; i < str.length; i++) {
    let ch = str.charCodeAt(i);
    if (ch >= 97 && ch <= 122) ch -= 32;
    hash = ((hash >>> 8) ^ UE_CRC_DEPRECATED[(hash ^ (ch & 0xff)) & 0xff]) >>> 0;
  }
  return hash & 0xffff;
}

function ueFNameCaseHash(str) {
  let crc = 0xffffffff;
  for (let i = 0; i < str.length; i++) {
    const ch = str.charCodeAt(i);
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[(crc ^ (ch & 0xff)) & 0xff]) >>> 0;
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[crc & 0xff]) >>> 0;
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[crc & 0xff]) >>> 0;
    crc = ((crc >>> 8) ^ UE_CRC_IEEE[crc & 0xff]) >>> 0;
  }
  return (~crc) & 0xffff;
}

function uePakFnv64(str, seed) {
  const FNV_OFFSET = 0xcbf29ce484222325n;
  const FNV_PRIME = 0x00000100000001b3n;
  const MASK64 = 0xffffffffffffffffn;
  let h = (FNV_OFFSET + BigInt(seed)) & MASK64;
  const lower = str.toLowerCase();
  for (let i = 0; i < lower.length; i++) {
    const ch = lower.charCodeAt(i);
    h ^= BigInt(ch & 0xff);
    h = (h * FNV_PRIME) & MASK64;
    h ^= BigInt((ch >> 8) & 0xff);
    h = (h * FNV_PRIME) & MASK64;
  }
  return h;
}

function sha1(buf) { return crypto.createHash("sha1").update(buf).digest(); }
function sha256Hex(buf) { return crypto.createHash("sha256").update(buf).digest("hex").toUpperCase(); }

function encodeFTextBase(key, sourceString) {
  const w = new Writer();
  w.u32(0); // Flags = 0
  w.i8(0);  // ETextHistoryType::Base = 0
  w.fstrAscii(""); // Namespace = ""
  w.fstrAscii(key);
  w.fstrAuto(sourceString);
  return w.toBuffer();
}

function encodeFTextStringTable(tableNameIdx, key) {
  const w = new Writer();
  w.u32(0);  // Flags = 0
  w.i8(11);  // ETextHistoryType::StringTableEntry = 11
  w.i32(tableNameIdx);
  w.i32(0);  // FName number = 0
  w.fstrAscii(key);
  return w.toBuffer();
}

// ============================================================================
// UE4 Pak v11 Reader
// ============================================================================

function openPak(pakPath) {
  const stat = fs.statSync(pakPath);
  const fd = fs.openSync(pakPath, "r");
  const tail = Buffer.alloc(512);
  fs.readSync(fd, tail, 0, 512, stat.size - 512);
  let mp = -1;
  for (let i = 508; i >= 0; i--) {
    if (tail.readUInt32LE(i) === PAK_MAGIC) { mp = i; break; }
  }
  if (mp < 0) throw new Error(`Invalid pak magic: ${pakPath}`);
  const idxOff = Number(tail.readBigInt64LE(mp + 8));
  const idxSz = Number(tail.readBigInt64LE(mp + 16));
  const idxBuf = Buffer.alloc(idxSz);
  fs.readSync(fd, idxBuf, 0, idxSz, idxOff);

  const r = new Reader(idxBuf);
  const mount = r.fstr();
  r.i32(); r.u64();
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
      if (mount.endsWith("/DreadHunger/") && norm.startsWith("Content/")) norm = norm.slice(8);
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

function readPakFile(pak, normPath) {
  const meta = pak.map.get(normPath);
  if (!meta) throw new Error(`Missing pak file: ${normPath}`);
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
  r.u8(); r.u32();

  if (compMethod === 0) {
    const out = Buffer.alloc(uncompSize);
    fs.readSync(pak.fd, out, 0, uncompSize, meta.fileOffset + r.off);
    if (!sha1(out).equals(storedHash)) throw new Error(`SHA1 mismatch (uncompressed): ${normPath}`);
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
    throw new Error(`SHA1/size mismatch (compressed): ${normPath}`);
  }
  const out = Buffer.concat(rawParts);
  if (out.length !== uncompSize) throw new Error(`Uncompressed size mismatch: ${normPath}`);
  return out;
}

// ============================================================================
// UE 4.26 Cooked UAsset Summary Parser Helper
// ============================================================================

function parseUAssetSummary(buf) {
  const r = new Reader(buf);
  if (r.u32() !== 0x9e2a83c1) throw new Error("Bad uasset tag");
  r.i32(); r.i32(); r.i32(); r.i32();
  const customVerCount = r.i32();
  for (let i = 0; i < customVerCount; i++) { r.bytes(16); r.i32(); }
  const offTotalHeaderSize = r.off;
  const totalHeaderSize = r.i32();
  r.fstr(); // FolderName
  const pkgFlags = r.u32();
  const offNameCount = r.off;
  const nameCount = r.i32();
  const nameOffset = r.i32();
  if ((pkgFlags & 0x80000000) === 0) r.fstr();
  const gathCount = r.i32(); const gathOffset = r.i32();
  const exportCount = r.i32();
  const offExportOffset = r.off;
  const exportOffset = r.i32();
  const offImportCount = r.off;
  const importCount = r.i32();
  const offImportOffset = r.off;
  const importOffset = r.i32();
  const offDependsOffset = r.off;
  const dependsOffset = r.i32();
  const offSoftPkgOffset = r.off + 4;
  const softPkgCount = r.i32(); const softPkgOffset = r.i32();
  const offSearchOffset = r.off;
  const searchOffset = r.i32();
  const offThumbOffset = r.off;
  const thumbOffset = r.i32();
  r.bytes(16); // GUID
  const genCount = r.i32();
  for (let i = 0; i < genCount; i++) { r.i32(); r.i32(); }
  for (let k = 0; k < 2; k++) { r.bytes(10); r.fstr(); }
  r.u32();
  const compChunks = r.i32(); for (let i = 0; i < compChunks; i++) r.bytes(16);
  r.u32();
  const addPkg = r.i32(); for (let i = 0; i < addPkg; i++) r.fstr();
  const offAssetRegOffset = r.off;
  const assetRegOffset = r.i32();
  const offBulkDataStartOffset = r.off;
  const bulkDataStartOffset = Number(r.i64());
  const worldTileOffset = r.i32();
  const chunkIdCount = r.i32(); for (let i = 0; i < chunkIdCount; i++) r.i32();
  const preloadDepCount = r.i32();
  const offPreloadDepOffset = r.off;
  const preloadDepOffset = r.i32();

  const nr = new Reader(buf, nameOffset);
  const names = [];
  const nameEntries = [];
  for (let i = 0; i < nameCount; i++) {
    const start = nr.off;
    const s = nr.fstr();
    const hNC = nr.u16();
    const hCP = nr.u16();
    if (ueFNameNonCaseHash(s) !== hNC || ueFNameCaseHash(s) !== hCP) {
      throw new Error(`FName hash mismatch on "${s}"`);
    }
    names.push(s);
    nameEntries.push({ idx: i, str: s, start, end: nr.off });
  }
  const nameEndOffset = nr.off;

  const er = new Reader(buf, exportOffset);
  const exports = [];
  for (let i = 0; i < exportCount; i++) {
    const startOff = er.off;
    er.i32(); er.i32(); er.i32(); er.i32();
    const objNameIdx = er.i32(); er.i32();
    er.u32();
    const serialSizeOff = er.off;
    const serialSize = Number(er.i64());
    const serialOffsetOff = er.off;
    const serialOffset = Number(er.i64());
    er.bytes(60);
    exports.push({ idx: i, name: names[objNameIdx], startOff, serialSizeOff, serialSize, serialOffsetOff, serialOffset });
  }

  return {
    offTotalHeaderSize, totalHeaderSize,
    offNameCount, nameCount, nameOffset, nameEndOffset,
    gathCount, gathOffset,
    exportCount, offExportOffset, exportOffset,
    offImportCount, importCount, offImportOffset, importOffset,
    offDependsOffset, dependsOffset,
    offSoftPkgOffset, softPkgCount, softPkgOffset,
    offSearchOffset, searchOffset, offThumbOffset, thumbOffset,
    offAssetRegOffset, assetRegOffset,
    offBulkDataStartOffset, bulkDataStartOffset,
    worldTileOffset,
    preloadDepCount, offPreloadDepOffset, preloadDepOffset,
    names, nameEntries, exports,
  };
}

// ============================================================================
// 1. Clean BP_DreadGameInstance (Vanilla 8 Roles + 5 Vanilla + 5 Mod Spells)
// ============================================================================

function buildCleanGameInstance(srcUasset, srcUexp) {
  const s = parseUAssetSummary(srcUasset);
  const { names } = s;

  const ir = new Reader(srcUasset, s.importOffset);
  const origImports = [];
  for (let i = 0; i < s.importCount; i++) {
    origImports.push({
      origIdx: -(i + 1),
      classPkgIdx: ir.i32(), classPkgNum: ir.i32(),
      classNameIdx: ir.i32(), classNameNum: ir.i32(),
      outerIdx: ir.i32(),
      objNameIdx: ir.i32(), objNameNum: ir.i32(),
    });
  }

  // Remove the 4 mod roles (-129..-134, -145..-146), keep 5 core mod spells (-135..-144 -> -129..-138)
  const removedOrigIndices = new Set([-129, -130, -131, -132, -133, -134, -145, -146]);
  for (const idx of removedOrigIndices) {
    const on = names[origImports[-idx - 1].objNameIdx];
    if (!/OldSailor|Explorer|Cannibal|Witch/.test(on)) {
      throw new Error(`Safety check failed: import ${idx} is "${on}"`);
    }
  }

  const keptImports = [];
  const remapImportIdx = new Map();
  for (const imp of origImports) {
    if (removedOrigIndices.has(imp.origIdx)) continue;
    const newIdx = -(keptImports.length + 1);
    remapImportIdx.set(imp.origIdx, newIdx);
    keptImports.push({ ...imp });
  }
  for (const imp of keptImports) {
    if (imp.outerIdx < 0) imp.outerIdx = remapImportIdx.get(imp.outerIdx);
  }

  const newImportWriter = new Writer();
  for (const imp of keptImports) {
    newImportWriter.i32(imp.classPkgIdx); newImportWriter.i32(imp.classPkgNum);
    newImportWriter.i32(imp.classNameIdx); newImportWriter.i32(imp.classNameNum);
    newImportWriter.i32(imp.outerIdx);
    newImportWriter.i32(imp.objNameIdx); newImportWriter.i32(imp.objNameNum);
  }
  const newImportBuf = newImportWriter.toBuffer();

  // Rebuild .uexp CDO (Export 8)
  const cdoExp = s.exports[s.exportCount - 1];
  const cdoUexpOff = cdoExp.serialOffset - s.totalHeaderSize;
  const cdoUexpEnd = cdoUexpOff + cdoExp.serialSize;

  const pr = new Reader(srcUexp, cdoUexpOff);
  let roleProp = null;
  let spellProp = null;
  while (pr.off < cdoUexpEnd) {
    const ni = pr.i32(); pr.i32();
    const pname = names[ni];
    if (pname === "None") break;
    const ti = pr.i32(); pr.i32();
    const tname = names[ti];
    const szOff = pr.off;
    const sz = pr.i32();
    pr.i32();
    if (tname === "StructProperty") { pr.i32(); pr.i32(); pr.bytes(16); }
    else if (tname === "EnumProperty" || tname === "ByteProperty") { pr.i32(); pr.i32(); }
    else if (tname === "BoolProperty") { pr.u8(); if (pr.u8()) pr.bytes(16); continue; }
    else if (tname === "ArrayProperty" || tname === "SetProperty") { pr.i32(); pr.i32(); }
    else if (tname === "MapProperty") { pr.i32(); pr.i32(); pr.i32(); pr.i32(); }
    if (pr.u8()) pr.bytes(16);
    const valStart = pr.off;
    const valBuf = pr.bytes(sz);
    if (pname === "PlayerRoleList") roleProp = { szOff, valStart, valEnd: pr.off, valBuf };
    if (pname === "ThrallSpells") spellProp = { szOff, valStart, valEnd: pr.off, valBuf };
  }

  const origRoleCnt = roleProp.valBuf.readInt32LE(0);
  const newRoles = [];
  for (let i = 0; i < origRoleCnt; i++) {
    const idx = roleProp.valBuf.readInt32LE(4 + i * 4);
    if (!removedOrigIndices.has(idx)) newRoles.push(remapImportIdx.get(idx));
  }
  const origSpellCnt = spellProp.valBuf.readInt32LE(0);
  const newSpells = [];
  for (let i = 0; i < origSpellCnt; i++) {
    newSpells.push(remapImportIdx.get(spellProp.valBuf.readInt32LE(4 + i * 4)));
  }

  const encArr = (items) => {
    const w = new Writer();
    w.i32(items.length);
    for (const x of items) w.i32(x);
    return w.toBuffer();
  };
  const newRoleVal = encArr(newRoles);
  const newSpellVal = encArr(newSpells);

  const uexpHead = Buffer.from(srcUexp.subarray(0, roleProp.valStart));
  uexpHead.writeInt32LE(newRoleVal.length, roleProp.szOff);
  const uexpMid = Buffer.from(srcUexp.subarray(roleProp.valEnd, spellProp.valStart));
  uexpMid.writeInt32LE(newSpellVal.length, spellProp.szOff - roleProp.valEnd);
  const uexpTail = Buffer.from(srcUexp.subarray(spellProp.valEnd));
  const outUexp = Buffer.concat([uexpHead, newRoleVal, uexpMid, newSpellVal, uexpTail]);
  const deltaUexp = outUexp.length - srcUexp.length;

  const deltaImport = newImportBuf.length - (s.exportOffset - s.importOffset);
  const uassetPre = Buffer.from(srcUasset.subarray(0, s.importOffset));
  const uassetPost = Buffer.from(srcUasset.subarray(s.exportOffset));
  for (const exp of s.exports) {
    uassetPost.writeBigInt64LE(BigInt(exp.serialOffset + deltaImport), exp.serialOffsetOff - s.exportOffset);
    if (exp.idx === s.exportCount - 1) {
      uassetPost.writeBigInt64LE(BigInt(exp.serialSize + deltaUexp), exp.serialSizeOff - s.exportOffset);
    }
  }
  const outUasset = Buffer.concat([uassetPre, newImportBuf, uassetPost]);
  outUasset.writeInt32LE(s.totalHeaderSize + deltaImport, s.offTotalHeaderSize);
  outUasset.writeInt32LE(s.exportOffset + deltaImport, s.offExportOffset);
  outUasset.writeInt32LE(keptImports.length, s.offImportCount);
  outUasset.writeInt32LE(s.dependsOffset + deltaImport, s.offDependsOffset);
  outUasset.writeInt32LE(s.assetRegOffset + deltaImport, s.offAssetRegOffset);
  outUasset.writeBigInt64LE(BigInt(s.bulkDataStartOffset + deltaImport + deltaUexp), s.offBulkDataStartOffset);
  outUasset.writeInt32LE(s.preloadDepOffset + deltaImport, s.offPreloadDepOffset);

  return {
    uasset: outUasset,
    uexp: outUexp,
    summary: {
      rolesCount: newRoles.length,
      spellsCount: newSpells.length,
      roleNames: newRoles.map((idx) => names[keptImports[-idx - 1].objNameIdx]),
      spellNames: newSpells.map((idx) => names[keptImports[-idx - 1].objNameIdx]),
    },
  };
}

// ============================================================================
// 2. Patch Spell CDO (Japanese FriendlyName/Description + CooldownTime + Duration)
// ============================================================================

function patchSpellCDO(srcUasset, srcUexp, patchSpec) {
  const s = parseUAssetSummary(srcUasset);
  const names = [...s.names];
  const addedNamesWriter = new Writer();

  function ensureName(str) {
    let idx = names.indexOf(str);
    if (idx >= 0) return idx;
    idx = names.length;
    names.push(str);
    addedNamesWriter.fstrAscii(str);
    addedNamesWriter.u16(ueFNameNonCaseHash(str));
    addedNamesWriter.u16(ueFNameCaseHash(str));
    return idx;
  }

  const idxFriendlyName = ensureName("FriendlyName");
  const idxDescription = ensureName("Description");
  const idxTextProp = ensureName("TextProperty");
  const idxOnlineCode = patchSpec.onlineCode ? ensureName("OnlineCode") : -1;
  const idxStrProp = patchSpec.onlineCode ? ensureName("StrProperty") : -1;
  const idxTargetingType = patchSpec.targetingType ? ensureName("TargetingType") : -1;
  const idxEnumProp = patchSpec.targetingType ? ensureName("EnumProperty") : -1;
  const idxEnumTypeName = patchSpec.targetingType ? ensureName("ESpellTargetingStyle") : -1;
  const idxEnumValName = patchSpec.targetingType ? ensureName(patchSpec.targetingType) : -1;
  const idxValidTargets = patchSpec.validCastingTargetsImportName ? ensureName("ValidCastingTargets") : -1;
  const idxArrayProp = patchSpec.validCastingTargetsImportName ? ensureName("ArrayProperty") : -1;
  const idxObjectProp = patchSpec.validCastingTargetsImportName ? ensureName("ObjectProperty") : -1;
  const idxBoolProp = patchSpec.boolOverrides ? ensureName("BoolProperty") : -1;
  const idxNone = ensureName("None");

  // Resolve import index for validCastingTargetsImportName if requested
  let validTargetImportIdx = 0;
  if (patchSpec.validCastingTargetsImportName) {
    const ir = new Reader(srcUasset, s.importOffset);
    for (let i = 0; i < s.importCount; i++) {
      ir.i32(); ir.i32(); // classPkg
      ir.i32(); ir.i32(); // className
      ir.i32();           // outer
      const objNameIdx = ir.i32(); ir.i32();
      if (s.names[objNameIdx] === patchSpec.validCastingTargetsImportName) {
        validTargetImportIdx = -(i + 1);
        break;
      }
    }
    if (validTargetImportIdx === 0) {
      throw new Error(`Import "${patchSpec.validCastingTargetsImportName}" not found in uasset`);
    }
  }

  const cdoExp = s.exports.find((e) => e.name.startsWith("Default__"));
  if (!cdoExp) throw new Error("CDO export not found");
  const cdoStart = cdoExp.serialOffset - s.totalHeaderSize;
  const cdoEnd = cdoStart + cdoExp.serialSize;

  // Parse all tagged properties in CDO so we can replace/insert cleanly
  const pr = new Reader(srcUexp, cdoStart);
  const rebuiltProps = [];
  let sawDescription = false;
  let sawOnlineCode = false;
  let sawTargetingType = false;
  let sawValidTargets = false;
  const seenBools = new Set();
  let noneOffset = -1;

  while (pr.off < cdoEnd) {
    const tagStart = pr.off;
    const ni = pr.i32(); pr.i32();
    const pname = names[ni];
    if (pname === "None") {
      noneOffset = tagStart;
      break;
    }
    const ti = pr.i32(); pr.i32();
    const tname = names[ti];
    const sz = pr.i32();
    const arrIdx = pr.i32();
    let structNameIdx = 0; let structGuid = null;
    let enumNameIdx = 0; let innerIdx = 0; let valTypeIdx = 0;
    let boolVal = 0;
    if (tname === "StructProperty") { structNameIdx = pr.i32(); pr.i32(); structGuid = pr.bytes(16); }
    else if (tname === "EnumProperty" || tname === "ByteProperty") { enumNameIdx = pr.i32(); pr.i32(); }
    else if (tname === "BoolProperty") {
      const boolValOff = pr.off;
      boolVal = pr.u8();
      const hasGuid = pr.u8(); if (hasGuid) pr.bytes(16);
      const copy = Buffer.from(srcUexp.subarray(tagStart, pr.off));
      if (patchSpec.boolOverrides && Object.prototype.hasOwnProperty.call(patchSpec.boolOverrides, pname)) {
        copy.writeUInt8(patchSpec.boolOverrides[pname] ? 1 : 0, boolValOff - tagStart);
        seenBools.add(pname);
      }
      rebuiltProps.push(copy);
      continue;
    } else if (tname === "ArrayProperty" || tname === "SetProperty") { innerIdx = pr.i32(); pr.i32(); }
    else if (tname === "MapProperty") { innerIdx = pr.i32(); pr.i32(); valTypeIdx = pr.i32(); pr.i32(); }
    const hasGuid = pr.u8();
    if (hasGuid) pr.bytes(16);
    const valStart = pr.off;
    const valBuf = pr.bytes(sz);
    const tagEnd = pr.off;

    if (pname === "ValidCastingTargets" && patchSpec.removeValidCastingTargets) {
      continue;
    } else if (pname === "ValidCastingTargets" && patchSpec.validCastingTargetsImportName) {
      sawValidTargets = true;
      const pw = new Writer();
      pw.i32(idxValidTargets); pw.i32(0);
      pw.i32(idxArrayProp); pw.i32(0);
      pw.i32(8); pw.i32(arrIdx);
      pw.i32(idxObjectProp); pw.i32(0);
      pw.u8(0);
      pw.i32(1); pw.i32(validTargetImportIdx);
      rebuiltProps.push(pw.toBuffer());
    } else if (pname === "TargetingType" && patchSpec.targetingType) {
      sawTargetingType = true;
      const pw = new Writer();
      pw.i32(idxTargetingType); pw.i32(0);
      pw.i32(idxEnumProp); pw.i32(0);
      pw.i32(8); pw.i32(arrIdx);
      pw.i32(idxEnumTypeName); pw.i32(0);
      pw.u8(0);
      pw.i32(idxEnumValName); pw.i32(0);
      rebuiltProps.push(pw.toBuffer());
    } else if (pname === "FriendlyName" && patchSpec.friendlyName) {
      const ftextBuf = encodeFTextBase(`${patchSpec.keyPrefix}_NAME`, patchSpec.friendlyName);
      const pw = new Writer();
      pw.i32(idxFriendlyName); pw.i32(0);
      pw.i32(idxTextProp); pw.i32(0);
      pw.i32(ftextBuf.length); pw.i32(arrIdx);
      pw.u8(0);
      pw.push(ftextBuf);
      rebuiltProps.push(pw.toBuffer());
    } else if (pname === "Description" && patchSpec.description) {
      sawDescription = true;
      const ftextBuf = encodeFTextBase(`${patchSpec.keyPrefix}_DESC`, patchSpec.description);
      const pw = new Writer();
      pw.i32(idxDescription); pw.i32(0);
      pw.i32(idxTextProp); pw.i32(0);
      pw.i32(ftextBuf.length); pw.i32(arrIdx);
      pw.u8(0);
      pw.push(ftextBuf);
      rebuiltProps.push(pw.toBuffer());
    } else if (pname === "OnlineCode" && patchSpec.onlineCode) {
      sawOnlineCode = true;
      const strValWriter = new Writer();
      strValWriter.fstrAscii(patchSpec.onlineCode);
      const strValBuf = strValWriter.toBuffer();
      const pw = new Writer();
      pw.i32(idxOnlineCode); pw.i32(0);
      pw.i32(idxStrProp); pw.i32(0);
      pw.i32(strValBuf.length); pw.i32(arrIdx);
      pw.u8(0);
      pw.push(strValBuf);
      rebuiltProps.push(pw.toBuffer());
    } else if (pname === "CooldownTime" && patchSpec.cooldownTime !== undefined) {
      const copy = Buffer.from(srcUexp.subarray(tagStart, tagEnd));
      copy.writeFloatLE(patchSpec.cooldownTime, valStart - tagStart);
      rebuiltProps.push(copy);
    } else if (pname === "Duration" && patchSpec.durationMap) {
      const copy = Buffer.from(srcUexp.subarray(tagStart, tagEnd));
      const relVal = valStart - tagStart;
      const cnt = copy.readInt32LE(relVal + 4);
      let q = relVal + 8;
      for (let j = 0; j < cnt; j++) {
        const enumKey = names[copy.readInt32LE(q)];
        q += 8;
        if (Object.prototype.hasOwnProperty.call(patchSpec.durationMap, enumKey)) {
          copy.writeFloatLE(patchSpec.durationMap[enumKey], q);
        }
        q += 4;
      }
      rebuiltProps.push(copy);
    } else {
      rebuiltProps.push(Buffer.from(srcUexp.subarray(tagStart, tagEnd)));
    }
  }

  // Insert missing requested properties right before None
  if (!sawDescription && patchSpec.description) {
    const ftextBuf = encodeFTextBase(`${patchSpec.keyPrefix}_DESC`, patchSpec.description);
    const pw = new Writer();
    pw.i32(idxDescription); pw.i32(0);
    pw.i32(idxTextProp); pw.i32(0);
    pw.i32(ftextBuf.length); pw.i32(0);
    pw.u8(0);
    pw.push(ftextBuf);
    rebuiltProps.push(pw.toBuffer());
  }
  if (!sawOnlineCode && patchSpec.onlineCode) {
    const strValWriter = new Writer();
    strValWriter.fstrAscii(patchSpec.onlineCode);
    const strValBuf = strValWriter.toBuffer();
    const pw = new Writer();
    pw.i32(idxOnlineCode); pw.i32(0);
    pw.i32(idxStrProp); pw.i32(0);
    pw.i32(strValBuf.length); pw.i32(0);
    pw.u8(0);
    pw.push(strValBuf);
    rebuiltProps.push(pw.toBuffer());
  }
  if (!sawTargetingType && patchSpec.targetingType) {
    const pw = new Writer();
    pw.i32(idxTargetingType); pw.i32(0);
    pw.i32(idxEnumProp); pw.i32(0);
    pw.i32(8); pw.i32(0);
    pw.i32(idxEnumTypeName); pw.i32(0);
    pw.u8(0);
    pw.i32(idxEnumValName); pw.i32(0);
    rebuiltProps.push(pw.toBuffer());
  }
  if (!sawValidTargets && patchSpec.validCastingTargetsImportName) {
    const pw = new Writer();
    pw.i32(idxValidTargets); pw.i32(0);
    pw.i32(idxArrayProp); pw.i32(0);
    pw.i32(8); pw.i32(0);
    pw.i32(idxObjectProp); pw.i32(0);
    pw.u8(0);
    pw.i32(1); pw.i32(validTargetImportIdx);
    rebuiltProps.push(pw.toBuffer());
  }
  if (patchSpec.boolOverrides) {
    for (const [bname, bval] of Object.entries(patchSpec.boolOverrides)) {
      if (seenBools.has(bname)) continue;
      const idxB = ensureName(bname);
      const pw = new Writer();
      pw.i32(idxB); pw.i32(0);
      pw.i32(idxBoolProp); pw.i32(0);
      pw.i32(0); pw.i32(0);
      pw.u8(bval ? 1 : 0);
      pw.u8(0);
      rebuiltProps.push(pw.toBuffer());
    }
  }

  if (noneOffset < 0) throw new Error("CDO None terminator not found");
  const cdoFooter = srcUexp.subarray(noneOffset, cdoEnd); // None + trailing bytes (usually just None)
  const newCdoBuf = Buffer.concat([...rebuiltProps, cdoFooter]);

  const outUexp = Buffer.concat([
    srcUexp.subarray(0, cdoStart),
    newCdoBuf,
    srcUexp.subarray(cdoEnd),
  ]);
  const deltaUexp = outUexp.length - srcUexp.length;

  // Splice any newly appended NameMap entries right at nameEndOffset (= importOffset when GatherableText=0)
  const addedNamesBuf = addedNamesWriter.toBuffer();
  const deltaName = addedNamesBuf.length;

  const uassetPre = Buffer.from(srcUasset.subarray(0, s.nameEndOffset));
  const uassetPost = Buffer.from(srcUasset.subarray(s.nameEndOffset));

  // Shift all export SerialOffsets (and update CDO SerialSize + any exports after CDO)
  for (const exp of s.exports) {
    const relOff = exp.serialOffsetOff - s.nameEndOffset;
    const relSz = exp.serialSizeOff - s.nameEndOffset;
    let newOff = exp.serialOffset + deltaName;
    if (exp.serialOffset > cdoExp.serialOffset) newOff += deltaUexp;
    uassetPost.writeBigInt64LE(BigInt(newOff), relOff);
    if (exp.idx === cdoExp.idx) {
      uassetPost.writeBigInt64LE(BigInt(exp.serialSize + deltaUexp), relSz);
    }
  }

  const outUasset = Buffer.concat([uassetPre, addedNamesBuf, uassetPost]);
  outUasset.writeInt32LE(s.totalHeaderSize + deltaName, s.offTotalHeaderSize);
  outUasset.writeInt32LE(names.length, s.offNameCount);
  outUasset.writeInt32LE(s.exportOffset + deltaName, s.offExportOffset);
  outUasset.writeInt32LE(s.importOffset + deltaName, s.offImportOffset);
  outUasset.writeInt32LE(s.dependsOffset + deltaName, s.offDependsOffset);
  if (s.softPkgOffset > 0) outUasset.writeInt32LE(s.softPkgOffset + deltaName, s.offSoftPkgOffset);
  if (s.searchOffset > 0) outUasset.writeInt32LE(s.searchOffset + deltaName, s.offSearchOffset);
  if (s.thumbOffset > 0) outUasset.writeInt32LE(s.thumbOffset + deltaName, s.offThumbOffset);
  if (s.assetRegOffset > 0) outUasset.writeInt32LE(s.assetRegOffset + deltaName, s.offAssetRegOffset);
  outUasset.writeBigInt64LE(BigInt(s.bulkDataStartOffset + deltaName + deltaUexp), s.offBulkDataStartOffset);
  if (s.preloadDepOffset > 0) outUasset.writeInt32LE(s.preloadDepOffset + deltaName, s.offPreloadDepOffset);

  return { uasset: outUasset, uexp: outUexp };
}

// ============================================================================
// 2B. Rename a Single FName Entry Inside a Cooked .uasset (Updates Hashes & Offsets)
// ============================================================================

function renameUAssetFName(srcUasset, oldName, newName) {
  const s = parseUAssetSummary(srcUasset);
  const entry = s.nameEntries.find((e) => e.str === oldName);
  if (!entry) throw new Error(`FName "${oldName}" not found in uasset`);

  const nw = new Writer();
  nw.fstrAscii(newName);
  nw.u16(ueFNameNonCaseHash(newName));
  nw.u16(ueFNameCaseHash(newName));
  const replBuf = nw.toBuffer();
  const deltaName = replBuf.length - (entry.end - entry.start);

  const outUasset = Buffer.concat([
    srcUasset.subarray(0, entry.start),
    replBuf,
    srcUasset.subarray(entry.end),
  ]);

  for (const exp of s.exports) {
    outUasset.writeBigInt64LE(BigInt(exp.serialOffset + deltaName), exp.serialOffsetOff + deltaName);
  }
  outUasset.writeInt32LE(s.totalHeaderSize + deltaName, s.offTotalHeaderSize);
  outUasset.writeInt32LE(s.exportOffset + deltaName, s.offExportOffset);
  outUasset.writeInt32LE(s.importOffset + deltaName, s.offImportOffset);
  outUasset.writeInt32LE(s.dependsOffset + deltaName, s.offDependsOffset);
  if (s.softPkgOffset > 0) outUasset.writeInt32LE(s.softPkgOffset + deltaName, s.offSoftPkgOffset);
  if (s.searchOffset > 0) outUasset.writeInt32LE(s.searchOffset + deltaName, s.offSearchOffset);
  if (s.thumbOffset > 0) outUasset.writeInt32LE(s.thumbOffset + deltaName, s.offThumbOffset);
  if (s.assetRegOffset > 0) outUasset.writeInt32LE(s.assetRegOffset + deltaName, s.offAssetRegOffset);
  outUasset.writeBigInt64LE(BigInt(s.bulkDataStartOffset + deltaName), s.offBulkDataStartOffset);
  if (s.preloadDepOffset > 0) outUasset.writeInt32LE(s.preloadDepOffset + deltaName, s.offPreloadDepOffset);

  // Round-trip verify all FName hashes and summary offsets
  parseUAssetSummary(outUasset);
  return outUasset;
}

// ============================================================================
// 2B-2. UE 4.26.1 Shared Kismet Bytecode Assembler & FProperty Helpers
//       All opcodes verified directly against GNatives in DreadHunger EXEs.
// ============================================================================

const KISMET_EX = {
  LocalVariable: 0x00,
  InstanceVariable: 0x01,
  Return: 0x04,
  Jump: 0x06,
  JumpIfNot: 0x07,
  Nothing: 0x0b,
  Let: 0x0f,
  LetBool: 0x14,
  EndFunctionParms: 0x16,
  Self: 0x17,
  Context: 0x19,
  FinalFunction: 0x1c,
  IntConst: 0x1d,
  FloatConst: 0x1e,
  StringConst: 0x1f,
  ObjectConst: 0x20,
  RotationConst: 0x22,
  VectorConst: 0x23,
  ByteConst: 0x24,
  True: 0x27,
  False: 0x28,
  NoObject: 0x2a,
  StructMemberContext: 0x42,
  LocalFinalFunction: 0x46,
  EndOfScript: 0x53,
  LetObj: 0x5f,
  LetWeakObjPtr: 0x60,
  CallMath: 0x68,
};

class KismetBuilder {
  constructor() {
    this.w = new Writer();
    this.memOff = 0;
    this.labels = new Map();
    this.fixups = []; // { diskOff, labelName } or { diskOff, rawU32 }
  }
  label(name) {
    if (this.labels.has(name)) throw new Error(`Duplicate label: ${name}`);
    this.labels.set(name, this.memOff);
  }
  u8(v) { this.w.u8(v); this.memOff += 1; }
  i32(v) { this.w.i32(v); this.memOff += 4; }
  u32(v) { this.w.u32(v); this.memOff += 4; }
  f32(v) { this.w.f32(v); this.memOff += 4; }
  byteConst(v) {
    this.u8(KISMET_EX.ByteConst);
    this.u8(v & 0xff);
  }
  vecConst(x, y, z) {
    this.u8(KISMET_EX.VectorConst);
    this.f32(x); this.f32(y); this.f32(z);
  }
  rotConst(pitch, yaw, roll) {
    this.u8(KISMET_EX.RotationConst);
    this.f32(pitch); this.f32(yaw); this.f32(roll);
  }
  pkgRef(idx) { this.w.i32(idx); this.memOff += 8; } // 4B FPackageIndex on disk -> 8B ptr in memory
  fieldPath(propNameIdx, ownerPkgIdx) {
    if (propNameIdx === null) {
      this.w.i32(0);
      this.w.i32(0);
      this.memOff += 8; // Empty FFieldPath -> 8B null FProperty* in memory
      return;
    }
    this.w.i32(1);
    this.w.i32(propNameIdx); this.w.i32(0);
    this.w.i32(ownerPkgIdx);
    this.memOff += 8; // 16B FFieldPath on disk -> 8B FProperty* in memory
  }
  strConst(asciiStr) {
    this.u8(KISMET_EX.StringConst);
    const raw = Buffer.from(asciiStr, "ascii");
    this.w.push(raw);
    this.w.u8(0);
    this.memOff += raw.length + 1;
  }
  localVar(propNameIdx, funcExpIdx) {
    this.u8(KISMET_EX.LocalVariable);
    this.fieldPath(propNameIdx, funcExpIdx);
  }
  instVar(propNameIdx, ownerPkgIdx) {
    this.u8(KISMET_EX.InstanceVariable);
    this.fieldPath(propNameIdx, ownerPkgIdx);
  }
  structMember(memberNameIdx, structPkgIdx, emitStructExpr) {
    this.u8(KISMET_EX.StructMemberContext);
    this.fieldPath(memberNameIdx, structPkgIdx);
    emitStructExpr();
  }
  jump(labelName) {
    this.u8(KISMET_EX.Jump);
    this.fixups.push({ diskOff: this.w.length, labelName });
    this.u32(0);
  }
  jumpIfNot(labelName, emitCondExpr) {
    this.u8(KISMET_EX.JumpIfNot);
    this.fixups.push({ diskOff: this.w.length, labelName });
    this.u32(0);
    emitCondExpr();
  }
  callMath(fnPkgIdx, emitArgs) {
    this.u8(KISMET_EX.CallMath);
    this.pkgRef(fnPkgIdx);
    emitArgs();
    this.u8(KISMET_EX.EndFunctionParms);
  }
  finalFunc(fnPkgIdx, emitArgs) {
    this.u8(KISMET_EX.FinalFunction);
    this.pkgRef(fnPkgIdx);
    emitArgs();
    this.u8(KISMET_EX.EndFunctionParms);
  }
  localFinalFunc(fnExpIdx, emitArgs) {
    this.u8(KISMET_EX.LocalFinalFunction);
    this.pkgRef(fnExpIdx);
    emitArgs();
    this.u8(KISMET_EX.EndFunctionParms);
  }
  context(emitObjExpr, rvalNameIdx, rvalOwnerIdx, emitCtxExpr) {
    this.u8(KISMET_EX.Context);
    emitObjExpr();
    const skipDiskOff = this.w.length;
    this.u32(0); // patched with in-memory byte length of ContextExpr
    this.fieldPath(rvalNameIdx, rvalOwnerIdx);
    const ctxMemStart = this.memOff;
    emitCtxExpr();
    const ctxMemLen = this.memOff - ctxMemStart;
    this.fixups.push({ diskOff: skipDiskOff, rawU32: ctxMemLen });
  }
  letObj(emitLhs, emitRhs) {
    this.u8(KISMET_EX.LetObj);
    emitLhs();
    emitRhs();
  }
  letWeakObjPtr(emitLhs, emitRhs) {
    this.u8(KISMET_EX.LetWeakObjPtr);
    emitLhs();
    emitRhs();
  }
  letBool(emitLhs, emitRhs) {
    this.u8(KISMET_EX.LetBool);
    emitLhs();
    emitRhs();
  }
  letProp(propNameIdx, ownerPkgIdx, emitLhs, emitRhs) {
    this.u8(KISMET_EX.Let);
    this.fieldPath(propNameIdx, ownerPkgIdx);
    emitLhs();
    emitRhs();
  }
  retNothing() {
    this.u8(KISMET_EX.Return);
    this.u8(KISMET_EX.Nothing);
  }
  finish() {
    this.u8(KISMET_EX.EndOfScript);
    const buf = this.w.toBuffer();
    for (const fx of this.fixups) {
      if (fx.rawU32 !== undefined) {
        buf.writeUInt32LE(fx.rawU32 >>> 0, fx.diskOff);
      } else {
        if (!this.labels.has(fx.labelName)) throw new Error(`Missing label: ${fx.labelName}`);
        buf.writeUInt32LE(this.labels.get(fx.labelName) >>> 0, fx.diskOff);
      }
    }
    return { buf, memSize: this.memOff, diskSize: buf.length };
  }
}

function writeFProp(w, nmNone, spec) {
  w.i32(spec.typeNameIdx); w.i32(0);
  w.i32(spec.nameIdx); w.i32(0);
  w.u32(spec.objFlags ?? 0x1); // RF_Public (0x00200001 on class vars, 0x1 on locals/parms)
  w.i32(1); // ArrayDim
  w.i32(spec.elemSize);
  w.u64(BigInt(spec.propFlags ?? 0));
  w.u16(0); // RepIndex
  w.i32(nmNone); w.i32(0); // RepNotifyFunc
  w.u8(0); // BlueprintReplicationCondition
  if (spec.kind === "Object") {
    w.i32(spec.propClassIdx);
  } else if (spec.kind === "Struct") {
    w.i32(spec.structIdx);
  } else if (spec.kind === "Bool") {
    w.u8(1); // FieldSize
    w.u8(0); // ByteOffset
    w.u8(1); // ByteMask
    w.u8(0xff); // FieldMask
    w.u8(1); // BoolSize
    w.u8(1); // bIsNativeBool
  }
}

function buildUFunctionPayload(nmNone, superIdx, props, kb, funcFlags) {
  const w = new Writer();
  w.i32(nmNone); w.i32(0); // empty tagged properties
  w.i32(0); // bHasGuid = false
  w.i32(superIdx);
  w.i32(0); // Children count = 0
  w.i32(props.length);
  for (const p of props) writeFProp(w, nmNone, p);
  const compiled = kb.finish();
  w.i32(compiled.memSize);  // BytecodeBufferSize (in-memory)
  w.i32(compiled.diskSize); // SerializedScriptSize (on-disk)
  w.push(compiled.buf);
  w.u32(funcFlags);
  w.i32(0); // EventGraphFunction = null
  w.i32(0); // EventGraphCallOffset = 0
  return w.toBuffer();
}

// ============================================================================
// 2B-3. Build Client-Only Every-Frame Disarm Watcher Actor
//       `/Game/Mods/TotemSpells/Intimidate/BP_IntimidateWatcher.{uasset,uexp}`
//
//       Why a dedicated local AActor instead of CDO timers on TS_Intimidate:
//         1. ADH_SpellManager::IsNetRelevantFor filters out non-thralls, so
//            crewmate clients NEVER receive a UDH_TotemSpell instance; instead,
//            ADH_GameStateBase::OnRep_ActiveSpells calls OnCast(GameState) on
//            the CDO Default__TS_Intimidate_C (where GetPlayerCaster()==NULL
//            and GetWorld()==NULL -> K2_SetTimer(Self) always fails!).
//         2. Spawning a client-only non-replicated AActor (bCanEverTick=true,
//            TickInterval=0.0f) in the active UWorld gives native every-frame
//            ReceiveTick(DeltaSeconds) execution, ULevel GC rooting, automatic
//            map-travel cleanup, and zero CDO state mutation.
//         3. Victim identity, 5000 UU range, exact 5/10/15s tier duration,
//            multi-thrall stacking, and victim death are all synced reliably
//            via ADH_HumanCharacter::SanityBoostRemaining (+0xFF0, COND_OwnerOnly,
//            written -1.0f while intimidated / 0.0f otherwise; verified zero
//            writes in engine Tick or gameplay across both binaries).
// ============================================================================

function buildIntimidateWatcherAsset(templateSpellUasset) {
  const ts = parseUAssetSummary(templateSpellUasset);
  if (ts.exportCount !== 3) {
    throw new Error(`Expected 3-export TS_Intimidate skeleton, got ${ts.exportCount}`);
  }
  if (ts.gathCount !== 0 || ts.softPkgCount !== 0 || ts.searchOffset !== 0 || ts.thumbOffset !== 0) {
    throw new Error("Unexpected optional header tables in TS_Intimidate template");
  }

  const names = [];
  const nameToIdx = new Map();
  function ensureName(str) {
    if (nameToIdx.has(str)) return nameToIdx.get(str);
    const idx = names.length;
    names.push(str);
    nameToIdx.set(str, idx);
    return idx;
  }

  const imports = [];
  function ensureImport(classPkg, className, outerIdx, objName) {
    for (let i = 0; i < imports.length; i++) {
      const imp = imports[i];
      if (names[imp.objNameIdx] === objName && names[imp.classNameIdx] === className && imp.outerIdx === outerIdx) {
        return -(i + 1);
      }
    }
    imports.push({
      classPkgIdx: ensureName(classPkg), classPkgNum: 0,
      classNameIdx: ensureName(className), classNameNum: 0,
      outerIdx,
      objNameIdx: ensureName(objName), objNameNum: 0,
    });
    return -imports.length;
  }

  // Imports (strictly verified against DreadHunger-Win64-Shipping.exe)
  const impPkgCore = ensureImport("/Script/CoreUObject", "Package", 0, "/Script/CoreUObject");
  const impPkgEng = ensureImport("/Script/CoreUObject", "Package", 0, "/Script/Engine");
  const impPkgDH = ensureImport("/Script/CoreUObject", "Package", 0, "/Script/DreadHunger");
  const impPkgFists = ensureImport("/Script/CoreUObject", "Package", 0, "/Game/Blueprints/Inventory/Fists/BP_Fists_Inventory");

  const impClsFunction = ensureImport("/Script/CoreUObject", "Class", impPkgCore, "Function");
  const impDefFunction = ensureImport("/Script/CoreUObject", "Function", impPkgCore, "Default__Function");
  const impClsObject = ensureImport("/Script/CoreUObject", "Class", impPkgCore, "Object");
  const impClsBPGC = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "BlueprintGeneratedClass");
  const impDefBPGC = ensureImport("/Script/Engine", "BlueprintGeneratedClass", impPkgEng, "Default__BlueprintGeneratedClass");
  const impClsActor = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "Actor");
  const impDefActor = ensureImport("/Script/Engine", "Actor", impPkgEng, "Default__Actor");
  const impClsKSL = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "KismetSystemLibrary");
  const impClsKML = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "KismetMathLibrary");

  const impClsDHHuman = ensureImport("/Script/CoreUObject", "Class", impPkgDH, "DH_HumanCharacter");
  const impClsDHChar = ensureImport("/Script/CoreUObject", "Class", impPkgDH, "DH_Character");
  const impClsDHInvMgr = ensureImport("/Script/CoreUObject", "Class", impPkgDH, "DH_InventoryManager");
  const impClsDHInv = ensureImport("/Script/CoreUObject", "Class", impPkgDH, "DH_Inventory");
  const impClsDHStatics = ensureImport("/Script/CoreUObject", "Class", impPkgDH, "DH_GameplayStatics");
  const impBPFistsC = ensureImport("/Script/Engine", "BlueprintGeneratedClass", impPkgFists, "BP_Fists_Inventory_C");
  const impFInventorySelection = ensureImport("/Script/CoreUObject", "ScriptStruct", impPkgDH, "InventorySelection");

  const impFnReceiveTick = ensureImport("/Script/CoreUObject", "Function", impClsActor, "ReceiveTick");
  const impFnReceiveDestroyed = ensureImport("/Script/CoreUObject", "Function", impClsActor, "ReceiveDestroyed");
  const impFnK2DestroyActor = ensureImport("/Script/CoreUObject", "Function", impClsActor, "K2_DestroyActor");
  const impFnIsLocalPlayerThrall = ensureImport("/Script/CoreUObject", "Function", impClsDHStatics, "IsLocalPlayerThrall");
  const impFnGetLocalHuman = ensureImport("/Script/CoreUObject", "Function", impClsDHStatics, "GetLocalHuman");
  const impFnIsAlive = ensureImport("/Script/CoreUObject", "Function", impClsDHChar, "IsAlive");
  const impFnGetInventory = ensureImport("/Script/CoreUObject", "Function", impClsDHChar, "GetInventory");
  const impFnGetSelectedInventory = ensureImport("/Script/CoreUObject", "Function", impClsDHHuman, "GetSelectedInventory");
  const impFnGetSanityBoostRemaining = ensureImport("/Script/CoreUObject", "Function", impClsDHHuman, "GetSanityBoostRemaining");
  const impFnIsAiming = ensureImport("/Script/CoreUObject", "Function", impClsDHHuman, "IsAiming");
  const impFnFindInventory = ensureImport("/Script/CoreUObject", "Function", impClsDHInvMgr, "FindInventory");
  const impFnAimInvSim = ensureImport("/Script/CoreUObject", "Function", impClsDHInvMgr, "AimInventory_Simulated");
  const impFnSelectInvSim = ensureImport("/Script/CoreUObject", "Function", impClsDHInvMgr, "SelectInventory_Simulated");
  const impFnIsValid = ensureImport("/Script/CoreUObject", "Function", impClsKSL, "IsValid");
  const impFnAddFloat = ensureImport("/Script/CoreUObject", "Function", impClsKML, "Add_FloatFloat");
  const impFnLessFloat = ensureImport("/Script/CoreUObject", "Function", impClsKML, "Less_FloatFloat");
  const impFnGreaterEqualFloat = ensureImport("/Script/CoreUObject", "Function", impClsKML, "GreaterEqual_FloatFloat");
  const impFnEqObj = ensureImport("/Script/CoreUObject", "Function", impClsKML, "EqualEqual_ObjectObject");

  // FNames for package, exports, properties, and CDO PrimaryActorTick
  const nmNone = ensureName("None");
  const nmEngine = ensureName("Engine");
  const nmObjectProperty = ensureName("ObjectProperty");
  const nmBoolProperty = ensureName("BoolProperty");
  const nmFloatProperty = ensureName("FloatProperty");
  const nmStructProperty = ensureName("StructProperty");
  const nmPrimaryActorTick = ensureName("PrimaryActorTick");
  const nmActorTickFunction = ensureName("ActorTickFunction");
  const nmBCanEverTick = ensureName("bCanEverTick");
  const nmBCanBeUsed = ensureName("bCanBeUsed");
  const nmBCanBeAimed = ensureName("bCanBeAimed");
  const nmReturnValue = ensureName("ReturnValue");
  const nmSlotIndex = ensureName("SlotIndex");
  const nmInventory = ensureName("Inventory");
  const nmDeltaSeconds = ensureName("DeltaSeconds");
  const nmReceiveTick = ensureName("ReceiveTick");
  const nmResetWatch = ensureName("ResetWatch");
  const nmReceiveDestroyed = ensureName("ReceiveDestroyed");
  const nmWatcherClass = ensureName("BP_IntimidateWatcher_C");
  const nmWatcherCdo = ensureName("Default__BP_IntimidateWatcher_C");
  const nmElapsedSec = ensureName("ElapsedSec");
  const nmBSawSignal = ensureName("bSawSignal");
  const nmCachedFists = ensureName("CachedFists");
  const nmBLockedFists = ensureName("bLockedFists");
  const nmOrigFistsCanUse = ensureName("OrigFistsCanUse");
  const nmOrigFistsCanAim = ensureName("OrigFistsCanAim");
  const nmLocalHuman = ensureName("LocalHuman");
  const nmLocalInvMgr = ensureName("LocalInvMgr");
  const nmLocalCurInv = ensureName("LocalCurInv");
  const nmLocalSel = ensureName("LocalSel");
  const nmLocalSig = ensureName("LocalSig");
  const nmLocalCond = ensureName("LocalCond");

  // 1-based export layout (5 exports):
  //   1 = ReceiveTick      (overrides AActor::ReceiveTick, runs every rendered frame)
  //   2 = ResetWatch       (0-param helper called by TS_Intimidate::OnCast on overlapping cast)
  //   3 = ReceiveDestroyed (overrides AActor::ReceiveDestroyed, belt-and-suspenders restore on external destroy)
  //   4 = BP_IntimidateWatcher_C (UBlueprintGeneratedClass, Super = AActor)
  //   5 = Default__BP_IntimidateWatcher_C (CDO with PrimaryActorTick.bCanEverTick = true)
  const EXP_TICK = 1;
  const EXP_RESET = 2;
  const EXP_DESTROYED = 3;
  const EXP_CLASS = 4;
  const EXP_CDO = 5;

  // Helper to emit idempotent restoration of CachedFists->bCanBeUsed / bCanBeAimed if currently locked
  function emitUnlockFists(kb, funcExpIdx, endLabel) {
    kb.jumpIfNot(endLabel, () => kb.instVar(nmBLockedFists, EXP_CLASS));
    kb.letBool(() => kb.instVar(nmBLockedFists, EXP_CLASS), () => kb.u8(KISMET_EX.False));
    kb.letBool(
      () => kb.localVar(nmLocalCond, funcExpIdx),
      () => kb.callMath(impFnIsValid, () => kb.instVar(nmCachedFists, EXP_CLASS)),
    );
    kb.jumpIfNot(endLabel, () => kb.localVar(nmLocalCond, funcExpIdx));
    kb.letBool(
      () => kb.context(
        () => kb.instVar(nmCachedFists, EXP_CLASS),
        null, 0,
        () => kb.instVar(nmBCanBeUsed, impClsDHInv),
      ),
      () => kb.instVar(nmOrigFistsCanUse, EXP_CLASS),
    );
    kb.letBool(
      () => kb.context(
        () => kb.instVar(nmCachedFists, EXP_CLASS),
        null, 0,
        () => kb.instVar(nmBCanBeAimed, impClsDHInv),
      ),
      () => kb.instVar(nmOrigFistsCanAim, EXP_CLASS),
    );
  }

  // --- Export 1: ReceiveTick(float DeltaSeconds) ---
  const kbTick = new KismetBuilder();
  // 1) ElapsedSec = ElapsedSec + DeltaSeconds
  kbTick.letProp(
    nmElapsedSec, EXP_CLASS,
    () => kbTick.instVar(nmElapsedSec, EXP_CLASS),
    () => kbTick.callMath(impFnAddFloat, () => {
      kbTick.instVar(nmElapsedSec, EXP_CLASS);
      kbTick.localVar(nmDeltaSeconds, EXP_TICK);
    }),
  );
  // 2) Failsafe ceiling: if (ElapsedSec >= 25.0f) goto L_DESTROY
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnGreaterEqualFloat, () => {
      kbTick.instVar(nmElapsedSec, EXP_CLASS);
      kbTick.u8(KISMET_EX.FloatConst); kbTick.f32(25.0);
    }),
  );
  kbTick.jumpIfNot("L_NOT_FAILSAFE", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.jump("L_DESTROY");
  kbTick.label("L_NOT_FAILSAFE");
  // 3) If local player is thrall -> destroy watcher
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnIsLocalPlayerThrall, () => kbTick.u8(KISMET_EX.Self)),
  );
  kbTick.jumpIfNot("L_NOT_THRALL", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.jump("L_DESTROY");
  kbTick.label("L_NOT_THRALL");
  // 4) LocalHuman = GetLocalHuman(Self); if (!IsValid(LocalHuman) || !LocalHuman->IsAlive()) goto L_DESTROY
  kbTick.letObj(
    () => kbTick.localVar(nmLocalHuman, EXP_TICK),
    () => kbTick.callMath(impFnGetLocalHuman, () => kbTick.u8(KISMET_EX.Self)),
  );
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnIsValid, () => kbTick.localVar(nmLocalHuman, EXP_TICK)),
  );
  kbTick.jumpIfNot("L_DESTROY", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.context(
      () => kbTick.localVar(nmLocalHuman, EXP_TICK),
      nmReturnValue, impFnIsAlive,
      () => kbTick.finalFunc(impFnIsAlive, () => {}),
    ),
  );
  kbTick.jumpIfNot("L_DESTROY", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  // 5) Check server-authoritative COND_OwnerOnly signal: LocalSig = LocalHuman->GetSanityBoostRemaining()
  kbTick.letProp(
    nmLocalSig, EXP_TICK,
    () => kbTick.localVar(nmLocalSig, EXP_TICK),
    () => kbTick.context(
      () => kbTick.localVar(nmLocalHuman, EXP_TICK),
      nmReturnValue, impFnGetSanityBoostRemaining,
      () => kbTick.finalFunc(impFnGetSanityBoostRemaining, () => {}),
    ),
  );
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnLessFloat, () => {
      kbTick.localVar(nmLocalSig, EXP_TICK);
      kbTick.u8(KISMET_EX.FloatConst); kbTick.f32(-0.5);
    }),
  );
  kbTick.jumpIfNot("L_NO_SIGNAL", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  // 6) Signal active (< -0.5f): mark bSawSignal=true and enforce empty hands + no attacking every rendered frame
  kbTick.letBool(() => kbTick.instVar(nmBSawSignal, EXP_CLASS), () => kbTick.u8(KISMET_EX.True));
  kbTick.letObj(
    () => kbTick.localVar(nmLocalInvMgr, EXP_TICK),
    () => kbTick.context(
      () => kbTick.localVar(nmLocalHuman, EXP_TICK),
      nmReturnValue, impFnGetInventory,
      () => kbTick.finalFunc(impFnGetInventory, () => {}),
    ),
  );
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnIsValid, () => kbTick.localVar(nmLocalInvMgr, EXP_TICK)),
  );
  kbTick.jumpIfNot("L_RET", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  // 6a) Cancel aiming only when LocalHuman->IsAiming() is true (avoids per-frame UpdateAimState timer + OnAimed churn)
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.context(
      () => kbTick.localVar(nmLocalHuman, EXP_TICK),
      nmReturnValue, impFnIsAiming,
      () => kbTick.finalFunc(impFnIsAiming, () => {}),
    ),
  );
  kbTick.jumpIfNot("L_NOT_AIMING", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.context(
    () => kbTick.localVar(nmLocalInvMgr, EXP_TICK),
    null, 0,
    () => kbTick.finalFunc(impFnAimInvSim, () => kbTick.u8(KISMET_EX.False)),
  );
  kbTick.label("L_NOT_AIMING");
  // 6b) Resolve & cache BP_Fists_Inventory instance on this watcher actor
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnIsValid, () => kbTick.instVar(nmCachedFists, EXP_CLASS)),
  );
  kbTick.jumpIfNot("L_FIND_FISTS", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.jump("L_HAS_FISTS");
  kbTick.label("L_FIND_FISTS");
  kbTick.letObj(
    () => kbTick.instVar(nmCachedFists, EXP_CLASS),
    () => kbTick.context(
      () => kbTick.localVar(nmLocalInvMgr, EXP_TICK),
      nmReturnValue, impFnFindInventory,
      () => kbTick.finalFunc(impFnFindInventory, () => {
        kbTick.u8(KISMET_EX.ObjectConst); kbTick.pkgRef(impBPFistsC);
        kbTick.u8(KISMET_EX.IntConst); kbTick.i32(0);
      }),
    ),
  );
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnIsValid, () => kbTick.instVar(nmCachedFists, EXP_CLASS)),
  );
  kbTick.jumpIfNot("L_RET", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.label("L_HAS_FISTS");
  // 6c) Every frame while intimidated: save original BP_Fists_Inventory flags once, then lock bCanBeUsed=false & bCanBeAimed=false
  //     so ADH_Inventory::CanUse_Implementation (0xe37890) & CanAim_Implementation (0xe37080) reject all client attacks/punches!
  kbTick.jumpIfNot("L_SAVE_FISTS_ORIG", () => kbTick.instVar(nmBLockedFists, EXP_CLASS));
  kbTick.jump("L_LOCK_FISTS");
  kbTick.label("L_SAVE_FISTS_ORIG");
  kbTick.letBool(
    () => kbTick.instVar(nmOrigFistsCanUse, EXP_CLASS),
    () => kbTick.context(
      () => kbTick.instVar(nmCachedFists, EXP_CLASS),
      nmBCanBeUsed, impClsDHInv,
      () => kbTick.instVar(nmBCanBeUsed, impClsDHInv),
    ),
  );
  kbTick.letBool(
    () => kbTick.instVar(nmOrigFistsCanAim, EXP_CLASS),
    () => kbTick.context(
      () => kbTick.instVar(nmCachedFists, EXP_CLASS),
      nmBCanBeAimed, impClsDHInv,
      () => kbTick.instVar(nmBCanBeAimed, impClsDHInv),
    ),
  );
  kbTick.letBool(() => kbTick.instVar(nmBLockedFists, EXP_CLASS), () => kbTick.u8(KISMET_EX.True));
  kbTick.label("L_LOCK_FISTS");
  kbTick.letBool(
    () => kbTick.context(
      () => kbTick.instVar(nmCachedFists, EXP_CLASS),
      null, 0,
      () => kbTick.instVar(nmBCanBeUsed, impClsDHInv),
    ),
    () => kbTick.u8(KISMET_EX.False),
  );
  kbTick.letBool(
    () => kbTick.context(
      () => kbTick.instVar(nmCachedFists, EXP_CLASS),
      null, 0,
      () => kbTick.instVar(nmBCanBeAimed, impClsDHInv),
    ),
    () => kbTick.u8(KISMET_EX.False),
  );
  // 6d) If SelectedInventory != CachedFists -> immediately force switch to BP_Fists_Inventory
  kbTick.letObj(
    () => kbTick.localVar(nmLocalCurInv, EXP_TICK),
    () => kbTick.context(
      () => kbTick.localVar(nmLocalHuman, EXP_TICK),
      nmReturnValue, impFnGetSelectedInventory,
      () => kbTick.finalFunc(impFnGetSelectedInventory, () => {}),
    ),
  );
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnEqObj, () => {
      kbTick.localVar(nmLocalCurInv, EXP_TICK);
      kbTick.instVar(nmCachedFists, EXP_CLASS);
    }),
  );
  kbTick.jumpIfNot("L_SWITCH_FISTS", () => kbTick.localVar(nmLocalCond, EXP_TICK));
  kbTick.jump("L_RET");
  kbTick.label("L_SWITCH_FISTS");
  kbTick.letProp(
    nmSlotIndex, impFInventorySelection,
    () => kbTick.structMember(nmSlotIndex, impFInventorySelection, () => kbTick.localVar(nmLocalSel, EXP_TICK)),
    () => { kbTick.u8(KISMET_EX.IntConst); kbTick.i32(-1); },
  );
  kbTick.letWeakObjPtr(
    () => kbTick.structMember(nmInventory, impFInventorySelection, () => kbTick.localVar(nmLocalSel, EXP_TICK)),
    () => kbTick.instVar(nmCachedFists, EXP_CLASS),
  );
  kbTick.context(
    () => kbTick.localVar(nmLocalInvMgr, EXP_TICK),
    null, 0,
    () => kbTick.finalFunc(impFnSelectInvSim, () => {
      kbTick.localVar(nmLocalSel, EXP_TICK);
      kbTick.u8(KISMET_EX.True);
    }),
  );
  kbTick.jump("L_RET");

  // 7) Signal inactive (>= -0.5f):
  //    - If we previously saw the signal -> server ended Intimidate -> restore & destroy immediately
  //    - Else (arming grace after spawn or ResetWatch): immediately restore fists if previously locked,
  //      then wait up to 1.5s arming grace for SanityBoostRemaining replication packet -> then destroy
  kbTick.label("L_NO_SIGNAL");
  kbTick.jumpIfNot("L_CHECK_GRACE", () => kbTick.instVar(nmBSawSignal, EXP_CLASS));
  kbTick.jump("L_DESTROY");
  kbTick.label("L_CHECK_GRACE");
  emitUnlockFists(kbTick, EXP_TICK, "L_GRACE_TIME");
  kbTick.label("L_GRACE_TIME");
  kbTick.letBool(
    () => kbTick.localVar(nmLocalCond, EXP_TICK),
    () => kbTick.callMath(impFnGreaterEqualFloat, () => {
      kbTick.instVar(nmElapsedSec, EXP_CLASS);
      kbTick.u8(KISMET_EX.FloatConst); kbTick.f32(1.5);
    }),
  );
  kbTick.jumpIfNot("L_RET", () => kbTick.localVar(nmLocalCond, EXP_TICK));

  kbTick.label("L_DESTROY");
  emitUnlockFists(kbTick, EXP_TICK, "L_DO_DESTROY");
  kbTick.label("L_DO_DESTROY");
  kbTick.finalFunc(impFnK2DestroyActor, () => {});
  kbTick.label("L_RET");
  kbTick.retNothing();

  const tickBuf = buildUFunctionPayload(
    nmNone,
    impFnReceiveTick,
    [
      { kind: "Float", typeNameIdx: nmFloatProperty, nameIdx: nmDeltaSeconds, elemSize: 4, propFlags: 0x94 },
      { kind: "Object", typeNameIdx: nmObjectProperty, nameIdx: nmLocalHuman, elemSize: 8, propFlags: 0, propClassIdx: impClsDHHuman },
      { kind: "Object", typeNameIdx: nmObjectProperty, nameIdx: nmLocalInvMgr, elemSize: 8, propFlags: 0, propClassIdx: impClsDHInvMgr },
      { kind: "Object", typeNameIdx: nmObjectProperty, nameIdx: nmLocalCurInv, elemSize: 8, propFlags: 0, propClassIdx: impClsDHInv },
      { kind: "Struct", typeNameIdx: nmStructProperty, nameIdx: nmLocalSel, elemSize: 12, propFlags: 0, structIdx: impFInventorySelection },
      { kind: "Float", typeNameIdx: nmFloatProperty, nameIdx: nmLocalSig, elemSize: 4, propFlags: 0 },
      { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmLocalCond, elemSize: 1, propFlags: 0 },
    ],
    kbTick,
    0x08020800, // FUNC_Event | FUNC_Public | FUNC_BlueprintEvent (exact match to BP_Fire::ReceiveTick)
  );

  // --- Export 2: ResetWatch() (refreshes failsafe & arming window on overlapping or back-to-back Intimidate) ---
  //     Note: Intentionally preserves bLockedFists / OrigFistsCanUse / OrigFistsCanAim so overlapping casts
  //     never overwrite the saved original flags with false.
  const kbReset = new KismetBuilder();
  kbReset.letProp(
    nmElapsedSec, EXP_CLASS,
    () => kbReset.instVar(nmElapsedSec, EXP_CLASS),
    () => { kbReset.u8(KISMET_EX.FloatConst); kbReset.f32(0.0); },
  );
  kbReset.letBool(
    () => kbReset.instVar(nmBSawSignal, EXP_CLASS),
    () => kbReset.u8(KISMET_EX.False),
  );
  kbReset.retNothing();
  const resetBuf = buildUFunctionPayload(
    nmNone,
    0,
    [],
    kbReset,
    0x04020001, // FUNC_Final | FUNC_Public | FUNC_BlueprintCallable
  );

  // --- Export 3: ReceiveDestroyed() (overrides AActor::ReceiveDestroyed, belt-and-suspenders restore on external teardown) ---
  const kbDestroyed = new KismetBuilder();
  emitUnlockFists(kbDestroyed, EXP_DESTROYED, "L_DESTROYED_RET");
  kbDestroyed.label("L_DESTROYED_RET");
  kbDestroyed.retNothing();
  const destroyedBuf = buildUFunctionPayload(
    nmNone,
    impFnReceiveDestroyed,
    [
      { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmLocalCond, elemSize: 1, propFlags: 0 },
    ],
    kbDestroyed,
    0x08020800, // FUNC_Event | FUNC_Public | FUNC_BlueprintEvent
  );

  // --- Export 4: BP_IntimidateWatcher_C (UBlueprintGeneratedClass, Super = /Script/Engine.Actor) ---
  const clsWriter = new Writer();
  clsWriter.i32(nmNone); clsWriter.i32(0); // empty tagged properties (no SimpleConstructionScript needed)
  clsWriter.i32(0); // bHasGuid = false
  clsWriter.i32(impClsActor); // SuperStruct = AActor
  // Children = [ReceiveTick(1), ResetWatch(2), ReceiveDestroyed(3)]
  clsWriter.i32(3);
  clsWriter.i32(EXP_TICK);
  clsWriter.i32(EXP_RESET);
  clsWriter.i32(EXP_DESTROYED);
  // ChildProperties (6 non-replicated instance properties)
  clsWriter.i32(6);
  writeFProp(clsWriter, nmNone, { kind: "Float", typeNameIdx: nmFloatProperty, nameIdx: nmElapsedSec, objFlags: 0x00200001, elemSize: 4, propFlags: 0x2000 });
  writeFProp(clsWriter, nmNone, { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmBSawSignal, objFlags: 0x00200001, elemSize: 1, propFlags: 0x2000 });
  writeFProp(clsWriter, nmNone, { kind: "Object", typeNameIdx: nmObjectProperty, nameIdx: nmCachedFists, objFlags: 0x00200001, elemSize: 8, propFlags: 0x2000, propClassIdx: impClsDHInv });
  writeFProp(clsWriter, nmNone, { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmBLockedFists, objFlags: 0x00200001, elemSize: 1, propFlags: 0x2000 });
  writeFProp(clsWriter, nmNone, { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmOrigFistsCanUse, objFlags: 0x00200001, elemSize: 1, propFlags: 0x2000 });
  writeFProp(clsWriter, nmNone, { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmOrigFistsCanAim, objFlags: 0x00200001, elemSize: 1, propFlags: 0x2000 });
  // Script (0, 0)
  clsWriter.i32(0);
  clsWriter.i32(0);
  // FuncMap (3 entries)
  clsWriter.i32(3);
  clsWriter.i32(nmReceiveTick); clsWriter.i32(0); clsWriter.i32(EXP_TICK);
  clsWriter.i32(nmResetWatch); clsWriter.i32(0); clsWriter.i32(EXP_RESET);
  clsWriter.i32(nmReceiveDestroyed); clsWriter.i32(0); clsWriter.i32(EXP_DESTROYED);
  // UClass 44-byte binary footer (verified byte-exact against cooked UE 4.26.1 BP_Fire_C / BP_BlackHole_C / TS_Intimidate_C)
  clsWriter.u32(0x00040814); // CLASS_Config | CLASS_Parsed | CLASS_MatchedSerializers | CLASS_CompiledFromBlueprint
  clsWriter.i32(impClsObject); // ClassWithin = /Script/CoreUObject.Object
  clsWriter.i32(nmEngine); clsWriter.i32(0); // ClassConfigName = "Engine"
  clsWriter.i32(0); // ClassGeneratedBy = null (cooked)
  clsWriter.i32(0); // Interfaces count = 0
  clsWriter.i32(0); // bDeprecatedForceScriptOrder = 0
  clsWriter.i32(nmNone); clsWriter.i32(0); // Dummy FName = "None"
  clsWriter.i32(1); // bCooked = 1
  clsWriter.i32(EXP_CDO); // ClassDefaultObject = Default__BP_IntimidateWatcher_C
  const clsBuf = clsWriter.toBuffer();

  // --- Export 5: Default__BP_IntimidateWatcher_C (PrimaryActorTick.bCanEverTick = true, bReplicates = false) ---
  const patInner = new Writer();
  patInner.i32(nmBCanEverTick); patInner.i32(0);
  patInner.i32(nmBoolProperty); patInner.i32(0);
  patInner.i32(0); patInner.i32(0); // Size=0, ArrayIndex=0
  patInner.u8(1); // BoolValue = true
  patInner.u8(0); // HasPropertyGuid = false
  patInner.i32(nmNone); patInner.i32(0);
  const patInnerBuf = patInner.toBuffer();

  const cdoWriter = new Writer();
  cdoWriter.i32(nmPrimaryActorTick); cdoWriter.i32(0);
  cdoWriter.i32(nmStructProperty); cdoWriter.i32(0);
  cdoWriter.i32(patInnerBuf.length); cdoWriter.i32(0);
  cdoWriter.i32(nmActorTickFunction); cdoWriter.i32(0);
  cdoWriter.push(Buffer.alloc(16, 0)); // StructGuid = 0
  cdoWriter.u8(0); // HasPropertyGuid = false
  cdoWriter.push(patInnerBuf);
  cdoWriter.i32(nmNone); cdoWriter.i32(0);
  // Note: CDOs (RF_ClassDefaultObject) do NOT serialize bHasGuid in UObject::Serialize;
  // writing a trailing u32(0) causes FLinkerLoad::Preload "Serial size mismatch: Got 91, Expected 95".
  const cdoBuf = cdoWriter.toBuffer();

  const exportPayloads = [tickBuf, resetBuf, destroyedBuf, clsBuf, cdoBuf];
  const uexpTail = Buffer.alloc(4);
  uexpTail.writeUInt32LE(0x9e2a83c1, 0);
  const outUexp = Buffer.concat([...exportPayloads, uexpTail]);

  // PreloadDependencies (UE 4.26.1 EDL)
  function uniq(arr) { return [...new Set(arr)]; }
  const expDepSpecs = [
    // 1: ReceiveTick
    {
      sbs: [impFnReceiveTick, impFInventorySelection, impClsDHInv],
      cbs: uniq([
        EXP_TICK, impClsActor, impClsDHHuman, impClsDHChar,
        impClsDHInvMgr, impClsDHInv, impClsDHStatics, impClsKSL, impClsKML, impBPFistsC,
        impFnK2DestroyActor, impFnIsLocalPlayerThrall, impFnGetLocalHuman, impFnIsAlive,
        impFnGetInventory, impFnGetSelectedInventory, impFnGetSanityBoostRemaining, impFnIsAiming,
        impFnFindInventory, impFnAimInvSim, impFnSelectInvSim, impFnIsValid,
        impFnAddFloat, impFnLessFloat, impFnGreaterEqualFloat, impFnEqObj,
      ]),
      sbc: [],
      cbc: [EXP_CLASS, impFnReceiveTick],
    },
    // 2: ResetWatch
    {
      sbs: [],
      cbs: [EXP_RESET],
      sbc: [],
      cbc: [EXP_CLASS],
    },
    // 3: ReceiveDestroyed
    {
      sbs: [impFnReceiveDestroyed, impClsDHInv],
      cbs: uniq([EXP_DESTROYED, impClsActor, impClsDHInv, impClsKSL, impFnIsValid]),
      sbc: [],
      cbc: [EXP_CLASS, impFnReceiveDestroyed],
    },
    // 4: BP_IntimidateWatcher_C
    {
      sbs: [impClsActor, impDefActor],
      cbs: uniq([EXP_TICK, EXP_RESET, EXP_DESTROYED, impClsObject, impClsDHInv]),
      sbc: [impClsBPGC, impDefBPGC],
      cbc: [impClsActor],
    },
    // 5: Default__BP_IntimidateWatcher_C
    {
      sbs: [],
      cbs: [],
      sbc: [EXP_CLASS, impDefActor],
      cbc: [],
    },
  ];
  const preloadDeps = [];
  const expDepMeta = [];
  for (const spec of expDepSpecs) {
    const firstIdx = preloadDeps.length;
    preloadDeps.push(...spec.sbs, ...spec.cbs, ...spec.sbc, ...spec.cbc);
    expDepMeta.push({ firstIdx, sbs: spec.sbs.length, cbs: spec.cbs.length, sbc: spec.sbc.length, cbc: spec.cbc.length });
  }

  // Copy 40B export misc templates from TS_Intimidate skeleton (zeroing PackageGuid)
  const origFnMisc = Buffer.from(templateSpellUasset.subarray(ts.exports[0].startOff + 44, ts.exports[0].startOff + 84));
  const origClsMisc = Buffer.from(templateSpellUasset.subarray(ts.exports[1].startOff + 44, ts.exports[1].startOff + 84));
  const origCdoMisc = Buffer.from(templateSpellUasset.subarray(ts.exports[2].startOff + 44, ts.exports[2].startOff + 84));
  origFnMisc.fill(0, 12, 28);
  origClsMisc.fill(0, 12, 28);
  origCdoMisc.fill(0, 12, 28);
  const origFnFlags = templateSpellUasset.readUInt32LE(ts.exports[0].startOff + 24);
  const origClsFlags = templateSpellUasset.readUInt32LE(ts.exports[1].startOff + 24);
  const origCdoFlags = templateSpellUasset.readUInt32LE(ts.exports[2].startOff + 24);

  const summaryBytes = Buffer.from(templateSpellUasset.subarray(0, ts.nameOffset));
  sha1(Buffer.from("DH_JP_BP_IntimidateWatcher_V2")).subarray(0, 16).copy(summaryBytes, ts.offThumbOffset + 4);

  const nameWriter = new Writer();
  for (const str of names) {
    nameWriter.fstrAscii(str);
    nameWriter.u16(ueFNameNonCaseHash(str));
    nameWriter.u16(ueFNameCaseHash(str));
  }
  const newNameBuf = nameWriter.toBuffer();

  const impWriter = new Writer();
  for (const imp of imports) {
    impWriter.i32(imp.classPkgIdx); impWriter.i32(imp.classPkgNum);
    impWriter.i32(imp.classNameIdx); impWriter.i32(imp.classNameNum);
    impWriter.i32(imp.outerIdx);
    impWriter.i32(imp.objNameIdx); impWriter.i32(imp.objNameNum);
  }
  const newImpBuf = impWriter.toBuffer();

  const newExportCount = 5;
  const newDependsBuf = Buffer.alloc(newExportCount * 4, 0);
  const newAssetRegBuf = Buffer.alloc(4, 0);
  const pdepWriter = new Writer();
  for (const dIdx of preloadDeps) pdepWriter.i32(dIdx);
  const newPdepBuf = pdepWriter.toBuffer();

  const newImportOffset = ts.nameOffset + newNameBuf.length;
  const newExportOffset = newImportOffset + newImpBuf.length;
  const newDependsOffset = newExportOffset + newExportCount * 104;
  const newAssetRegOffset = newDependsOffset + newDependsBuf.length;
  const newPreloadDepOffset = newAssetRegOffset + newAssetRegBuf.length;
  const newTotalHeaderSize = newPreloadDepOffset + newPdepBuf.length;

  const expDefs = [
    { cls: impClsFunction, sup: impFnReceiveTick, tmpl: impDefFunction, out: EXP_CLASS, nameIdx: nmReceiveTick, flags: origFnFlags, misc: origFnMisc },
    { cls: impClsFunction, sup: 0, tmpl: impDefFunction, out: EXP_CLASS, nameIdx: nmResetWatch, flags: origFnFlags, misc: origFnMisc },
    { cls: impClsFunction, sup: impFnReceiveDestroyed, tmpl: impDefFunction, out: EXP_CLASS, nameIdx: nmReceiveDestroyed, flags: origFnFlags, misc: origFnMisc },
    { cls: impClsBPGC, sup: impClsActor, tmpl: impDefBPGC, out: 0, nameIdx: nmWatcherClass, flags: origClsFlags, misc: origClsMisc },
    { cls: EXP_CLASS, sup: 0, tmpl: impDefActor, out: 0, nameIdx: nmWatcherCdo, flags: origCdoFlags, misc: origCdoMisc },
  ];

  const expWriter = new Writer();
  let curSerialOff = newTotalHeaderSize;
  for (let i = 0; i < newExportCount; i++) {
    const ed = expDefs[i];
    const sz = exportPayloads[i].length;
    const dm = expDepMeta[i];
    expWriter.i32(ed.cls);
    expWriter.i32(ed.sup);
    expWriter.i32(ed.tmpl);
    expWriter.i32(ed.out);
    expWriter.i32(ed.nameIdx); expWriter.i32(0);
    expWriter.u32(ed.flags);
    expWriter.i64(sz);
    expWriter.i64(curSerialOff);
    expWriter.push(ed.misc);
    expWriter.i32(dm.firstIdx);
    expWriter.i32(dm.sbs);
    expWriter.i32(dm.cbs);
    expWriter.i32(dm.sbc);
    expWriter.i32(dm.cbc);
    curSerialOff += sz;
  }
  const newExpBuf = expWriter.toBuffer();

  summaryBytes.writeInt32LE(newTotalHeaderSize, ts.offTotalHeaderSize);
  summaryBytes.writeInt32LE(names.length, ts.offNameCount);
  summaryBytes.writeInt32LE(newExportCount, ts.offExportOffset - 4);
  summaryBytes.writeInt32LE(newExportOffset, ts.offExportOffset);
  summaryBytes.writeInt32LE(imports.length, ts.offImportCount);
  summaryBytes.writeInt32LE(newImportOffset, ts.offImportOffset);
  summaryBytes.writeInt32LE(newDependsOffset, ts.offDependsOffset);
  summaryBytes.writeInt32LE(newAssetRegOffset, ts.offAssetRegOffset);
  summaryBytes.writeBigInt64LE(BigInt(newTotalHeaderSize + outUexp.length - 4), ts.offBulkDataStartOffset);
  summaryBytes.writeInt32LE(preloadDeps.length, ts.offPreloadDepOffset - 4);
  summaryBytes.writeInt32LE(newPreloadDepOffset, ts.offPreloadDepOffset);
  const genCountOff = ts.offThumbOffset + 4 + 16;
  if (summaryBytes.readInt32LE(genCountOff) >= 1) {
    summaryBytes.writeInt32LE(newExportCount, genCountOff + 4);
    summaryBytes.writeInt32LE(names.length, genCountOff + 8);
  }

  const outUasset = Buffer.concat([summaryBytes, newNameBuf, newImpBuf, newExpBuf, newDependsBuf, newAssetRegBuf, newPdepBuf]);
  if (outUasset.length !== newTotalHeaderSize) {
    throw new Error(`BP_IntimidateWatcher header mismatch: actual=${outUasset.length} expected=${newTotalHeaderSize}`);
  }
  parseUAssetSummary(outUasset);
  return { uasset: outUasset, uexp: outUexp, importsCount: imports.length, exportsCount: newExportCount, preloadDepsCount: preloadDeps.length };
}

// ============================================================================
// 2B-4. Inject CDO-Safe OnCast(WorldContext) Into TS_Intimidate
//       Invoked on Default__TS_Intimidate_C by ADH_GameStateBase::OnRep_ActiveSpells
//       on non-thrall clients. Spawns (or refreshes via ResetWatch) the single
//       client-only BP_IntimidateWatcher_C actor in WorldContext's UWorld.
//       Zero new CDO properties / zero NetRPCs -> ClassNetCacheChecksum stays
//       bit-identical (0x877a9867) to the server zero-asset UClass!
// ============================================================================

function injectIntimidateClientDisarm(srcUasset, srcUexp) {
  const s = parseUAssetSummary(srcUasset);
  if (s.exportCount !== 3) {
    throw new Error(`Expected 3 exports in TS_Intimidate, got ${s.exportCount}`);
  }
  const names = [...s.names];
  const nameToIdx = new Map(names.map((n, i) => [n, i]));
  const addedNamesWriter = new Writer();

  function ensureName(str) {
    if (nameToIdx.has(str)) return nameToIdx.get(str);
    const idx = names.length;
    names.push(str);
    nameToIdx.set(str, idx);
    addedNamesWriter.fstrAscii(str);
    addedNamesWriter.u16(ueFNameNonCaseHash(str));
    addedNamesWriter.u16(ueFNameCaseHash(str));
    return idx;
  }

  // Read original imports (-1 .. -importCount) so all existing negative indices stay identical
  const ir = new Reader(srcUasset, s.importOffset);
  const imports = [];
  for (let i = 0; i < s.importCount; i++) {
    imports.push({
      classPkgIdx: ir.i32(), classPkgNum: ir.i32(),
      classNameIdx: ir.i32(), classNameNum: ir.i32(),
      outerIdx: ir.i32(),
      objNameIdx: ir.i32(), objNameNum: ir.i32(),
    });
  }

  function findImport(objName, className = null, outerIdx = null) {
    for (let i = 0; i < imports.length; i++) {
      const imp = imports[i];
      if (names[imp.objNameIdx] !== objName) continue;
      if (className !== null && names[imp.classNameIdx] !== className) continue;
      if (outerIdx !== null && imp.outerIdx !== outerIdx) continue;
      return -(i + 1);
    }
    return 0;
  }

  function ensureImport(classPkg, className, outerIdx, objName) {
    const existing = findImport(objName, className, outerIdx);
    if (existing !== 0) return existing;
    imports.push({
      classPkgIdx: ensureName(classPkg), classPkgNum: 0,
      classNameIdx: ensureName(className), classNameNum: 0,
      outerIdx,
      objNameIdx: ensureName(objName), objNameNum: 0,
    });
    return -imports.length;
  }

  // Existing core imports verified by name
  const impPkgCore = findImport("/Script/CoreUObject", "Package", 0);
  const impPkgDH = findImport("/Script/DreadHunger", "Package", 0);
  const impPkgEng = findImport("/Script/Engine", "Package", 0);
  const impClsFunction = findImport("Function", "Class", impPkgCore);
  const impClsObject = findImport("Object", "Class", impPkgCore);
  const impClsTotemSpell = findImport("DH_TotemSpell", "Class", impPkgDH);
  const impClsActor = findImport("Actor", "Class", impPkgEng);
  const impClsBPGC = findImport("BlueprintGeneratedClass", "Class", impPkgEng);
  const impDefBPGC = findImport("Default__BlueprintGeneratedClass", "BlueprintGeneratedClass", impPkgEng);
  const impDefTotemSpell = findImport("Default__DH_TotemSpell", "DH_TotemSpell", impPkgDH);
  const impDefFunction = findImport("Default__Function", "Function", impPkgCore);
  const impFnCanCast = findImport("CanCast", "Function", impClsTotemSpell);
  const impBPHuman = findImport("BP_HumanCharacter_C", "BlueprintGeneratedClass");
  const impSound = findImport("sfx_IntimidateCast", "SoundWave");
  const impIcon = findImport("T_Intimidate_Icon", "Texture2D");
  if (!impPkgCore || !impPkgDH || !impPkgEng || !impClsFunction || !impClsObject ||
      !impClsTotemSpell || !impClsActor || !impClsBPGC || !impDefBPGC || !impDefTotemSpell ||
      !impDefFunction || !impFnCanCast || !impBPHuman || !impSound || !impIcon) {
    throw new Error("Missing expected base import in TS_Intimidate.uasset");
  }

  // New imports for spawning/refreshing client-only BP_IntimidateWatcher_C
  const impPkgWatcher = ensureImport("/Script/CoreUObject", "Package", 0, "/Game/Mods/TotemSpells/Intimidate/BP_IntimidateWatcher");
  const impClsWatcher = ensureImport("/Script/Engine", "BlueprintGeneratedClass", impPkgWatcher, "BP_IntimidateWatcher_C");
  const impFnResetWatch = ensureImport("/Script/CoreUObject", "Function", impClsWatcher, "ResetWatch");

  const impFTransform = ensureImport("/Script/CoreUObject", "ScriptStruct", impPkgCore, "Transform");
  const impClsDHStatics = ensureImport("/Script/CoreUObject", "Class", impPkgDH, "DH_GameplayStatics");
  const impClsGS = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "GameplayStatics");
  const impClsKSL = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "KismetSystemLibrary");
  const impClsKML = ensureImport("/Script/CoreUObject", "Class", impPkgEng, "KismetMathLibrary");

  const impFnOnCast = ensureImport("/Script/CoreUObject", "Function", impClsTotemSpell, "OnCast");
  const impFnIsLocalPlayerThrall = ensureImport("/Script/CoreUObject", "Function", impClsDHStatics, "IsLocalPlayerThrall");
  const impFnGetActorOfClass = ensureImport("/Script/CoreUObject", "Function", impClsGS, "GetActorOfClass");
  const impFnBeginDeferredSpawn = ensureImport("/Script/CoreUObject", "Function", impClsGS, "BeginDeferredActorSpawnFromClass");
  const impFnFinishSpawning = ensureImport("/Script/CoreUObject", "Function", impClsGS, "FinishSpawningActor");
  const impFnIsValid = ensureImport("/Script/CoreUObject", "Function", impClsKSL, "IsValid");
  const impFnMakeTransform = ensureImport("/Script/CoreUObject", "Function", impClsKML, "MakeTransform");

  const nmNone = ensureName("None");
  const nmObjectProperty = ensureName("ObjectProperty");
  const nmBoolProperty = ensureName("BoolProperty");
  const nmStructProperty = ensureName("StructProperty");
  const nmWorldContext = ensureName("WorldContext");
  const nmOnCast = ensureName("OnCast");
  const nmLocalWatcher = ensureName("LocalWatcher");
  const nmLocalTransform = ensureName("LocalTransform");
  const nmLocalCond = ensureName("LocalCond");

  // Export indices (1-based) in rebuilt TS_Intimidate (4 exports):
  //   1 = CanCast (preserved verbatim from original exp[0])
  //   2 = OnCast  (overrides UDH_TotemSpell::OnCast; runs on CDO for non-thrall clients)
  //   3 = TS_Intimidate_C (UBlueprintGeneratedClass — ZERO extra class vars!)
  //   4 = Default__TS_Intimidate_C (CDO, preserved verbatim from original exp[2])
  const EXP_CANCAST = 1;
  const EXP_ONCAST = 2;
  const EXP_CLASS = 3;
  const EXP_CDO = 4;

  // --- Export 2: OnCast(AActor* WorldContext) ---
  const kbOnCast = new KismetBuilder();
  // 1) Skip thralls
  kbOnCast.letBool(
    () => kbOnCast.localVar(nmLocalCond, EXP_ONCAST),
    () => kbOnCast.callMath(impFnIsLocalPlayerThrall, () => kbOnCast.localVar(nmWorldContext, EXP_ONCAST)),
  );
  kbOnCast.jumpIfNot("L_NOT_THRALL", () => kbOnCast.localVar(nmLocalCond, EXP_ONCAST));
  kbOnCast.jump("L_RET");
  kbOnCast.label("L_NOT_THRALL");
  // 2) If a BP_IntimidateWatcher_C already exists in this world, refresh its failsafe timer via ResetWatch()
  kbOnCast.letObj(
    () => kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST),
    () => kbOnCast.callMath(impFnGetActorOfClass, () => {
      kbOnCast.localVar(nmWorldContext, EXP_ONCAST);
      kbOnCast.u8(KISMET_EX.ObjectConst); kbOnCast.pkgRef(impClsWatcher);
    }),
  );
  kbOnCast.letBool(
    () => kbOnCast.localVar(nmLocalCond, EXP_ONCAST),
    () => kbOnCast.callMath(impFnIsValid, () => kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST)),
  );
  kbOnCast.jumpIfNot("L_SPAWN_NEW", () => kbOnCast.localVar(nmLocalCond, EXP_ONCAST));
  kbOnCast.context(
    () => kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST),
    null, 0,
    () => kbOnCast.finalFunc(impFnResetWatch, () => {}),
  );
  kbOnCast.jump("L_RET");
  // 3) Spawn client-only BP_IntimidateWatcher_C in WorldContext's UWorld (AlwaysSpawn=1, identity transform)
  kbOnCast.label("L_SPAWN_NEW");
  kbOnCast.letProp(
    nmLocalTransform, EXP_ONCAST,
    () => kbOnCast.localVar(nmLocalTransform, EXP_ONCAST),
    () => kbOnCast.callMath(impFnMakeTransform, () => {
      kbOnCast.vecConst(0.0, 0.0, 0.0);
      kbOnCast.rotConst(0.0, 0.0, 0.0);
      kbOnCast.vecConst(1.0, 1.0, 1.0);
    }),
  );
  kbOnCast.letObj(
    () => kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST),
    () => kbOnCast.callMath(impFnBeginDeferredSpawn, () => {
      kbOnCast.localVar(nmWorldContext, EXP_ONCAST);
      kbOnCast.u8(KISMET_EX.ObjectConst); kbOnCast.pkgRef(impClsWatcher);
      kbOnCast.localVar(nmLocalTransform, EXP_ONCAST);
      kbOnCast.byteConst(1); // ESpawnActorCollisionHandlingMethod::AlwaysSpawn
      kbOnCast.u8(KISMET_EX.NoObject);
    }),
  );
  kbOnCast.letBool(
    () => kbOnCast.localVar(nmLocalCond, EXP_ONCAST),
    () => kbOnCast.callMath(impFnIsValid, () => kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST)),
  );
  kbOnCast.jumpIfNot("L_RET", () => kbOnCast.localVar(nmLocalCond, EXP_ONCAST));
  kbOnCast.letObj(
    () => kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST),
    () => kbOnCast.callMath(impFnFinishSpawning, () => {
      kbOnCast.localVar(nmLocalWatcher, EXP_ONCAST);
      kbOnCast.localVar(nmLocalTransform, EXP_ONCAST);
    }),
  );
  kbOnCast.label("L_RET");
  kbOnCast.retNothing();

  const onCastBuf = buildUFunctionPayload(
    nmNone,
    impFnOnCast,
    [
      { kind: "Object", typeNameIdx: nmObjectProperty, nameIdx: nmWorldContext, elemSize: 8, propFlags: 0x96, propClassIdx: impClsActor },
      { kind: "Object", typeNameIdx: nmObjectProperty, nameIdx: nmLocalWatcher, elemSize: 8, propFlags: 0, propClassIdx: impClsActor },
      { kind: "Struct", typeNameIdx: nmStructProperty, nameIdx: nmLocalTransform, elemSize: 48, propFlags: 0, structIdx: impFTransform },
      { kind: "Bool", typeNameIdx: nmBoolProperty, nameIdx: nmLocalCond, elemSize: 1, propFlags: 0 },
    ],
    kbOnCast,
    0x0c020800, // FUNC_Event | FUNC_Public | FUNC_BlueprintEvent
  );

  // --- Preserve Export 1 (CanCast) and Export 4 (Default__TS_Intimidate_C) verbatim ---
  const origCanCastExp = s.exports[0];
  const origClsExp = s.exports[1];
  const origCdoExp = s.exports[2];
  const canCastBuf = Buffer.from(srcUexp.subarray(
    origCanCastExp.serialOffset - s.totalHeaderSize,
    origCanCastExp.serialOffset - s.totalHeaderSize + origCanCastExp.serialSize,
  ));
  const cdoBuf = Buffer.from(srcUexp.subarray(
    origCdoExp.serialOffset - s.totalHeaderSize,
    origCdoExp.serialOffset - s.totalHeaderSize + origCdoExp.serialSize,
  ));
  const uexpTail = srcUexp.subarray(srcUexp.length - 4); // 0x9E2A83C1 package file tag

  // --- Rebuild Export 3 (TS_Intimidate_C): keep original 2 ChildProperties untouched, register OnCast ---
  const origClsStart = origClsExp.serialOffset - s.totalHeaderSize;
  const origClsBuf = srcUexp.subarray(origClsStart, origClsStart + origClsExp.serialSize);
  if (origClsBuf.readInt32LE(16) !== 1 || origClsBuf.readInt32LE(24) !== 2 || origClsBuf.readInt32LE(134) !== 1) {
    throw new Error("Unexpected TS_Intimidate_C binary layout");
  }
  const origChildPropsSlice = origClsBuf.subarray(28, 126);
  const origClassFooterBeforeCdo = origClsBuf.subarray(150, 190); // ClassFlags..bCooked (40B)

  const clsWriter = new Writer();
  clsWriter.push(origClsBuf.subarray(0, 16)); // None + hasGuid + SuperStruct
  // Children = [CanCast(1), OnCast(2)]
  clsWriter.i32(2);
  clsWriter.i32(EXP_CANCAST);
  clsWriter.i32(EXP_ONCAST);
  // ChildProperties = original 2 properties verbatim (0 added to CDO!)
  clsWriter.i32(2);
  clsWriter.push(origChildPropsSlice);
  // Script (0, 0)
  clsWriter.i32(0);
  clsWriter.i32(0);
  // FuncMap (2 entries)
  clsWriter.i32(2);
  clsWriter.i32(ensureName("CanCast")); clsWriter.i32(0); clsWriter.i32(EXP_CANCAST);
  clsWriter.i32(nmOnCast); clsWriter.i32(0); clsWriter.i32(EXP_ONCAST);
  // ClassFlags..bCooked + updated ClassDefaultObject = EXP_CDO (4)
  clsWriter.push(origClassFooterBeforeCdo);
  clsWriter.i32(EXP_CDO);
  const clsBuf = clsWriter.toBuffer();

  // Assemble new .uexp
  const exportPayloads = [canCastBuf, onCastBuf, clsBuf, cdoBuf];
  const outUexp = Buffer.concat([...exportPayloads, uexpTail]);

  // --- Rebuild PreloadDependencies (UE 4.26.1 EDL) ---
  function uniq(arr) { return [...new Set(arr)]; }
  const expDepSpecs = [
    // 1: CanCast
    { sbs: [impFnCanCast], cbs: [EXP_CANCAST, impClsTotemSpell, impClsActor], sbc: [], cbc: [EXP_CLASS, impFnCanCast] },
    // 2: OnCast
    {
      sbs: [impFnOnCast, impFTransform],
      cbs: uniq([
        EXP_ONCAST, impClsTotemSpell, impClsActor, impClsDHStatics, impClsGS,
        impClsKSL, impClsKML, impClsWatcher, impFnResetWatch,
        impFnIsLocalPlayerThrall, impFnGetActorOfClass, impFnBeginDeferredSpawn,
        impFnFinishSpawning, impFnIsValid, impFnMakeTransform,
      ]),
      sbc: [],
      cbc: [EXP_CLASS, impFnOnCast],
    },
    // 3: TS_Intimidate_C
    {
      sbs: [impClsTotemSpell, impDefTotemSpell],
      cbs: uniq([EXP_CANCAST, EXP_ONCAST, impBPHuman]),
      sbc: [impClsBPGC, impDefBPGC],
      cbc: [impClsTotemSpell],
    },
    // 4: Default__TS_Intimidate_C
    {
      sbs: [],
      cbs: [impIcon, impBPHuman, impSound],
      sbc: [EXP_CLASS, impDefTotemSpell],
      cbc: [],
    },
  ];
  const preloadDeps = [];
  const expDepMeta = [];
  for (const spec of expDepSpecs) {
    const firstIdx = preloadDeps.length;
    preloadDeps.push(...spec.sbs, ...spec.cbs, ...spec.sbc, ...spec.cbc);
    expDepMeta.push({
      firstIdx,
      sbs: spec.sbs.length,
      cbs: spec.cbs.length,
      sbc: spec.sbc.length,
      cbc: spec.cbc.length,
    });
  }

  // Copy flags/misc bytes (+44..+84) from original CanCast / TS_Intimidate_C / CDO FObjectExport templates
  const origFnMisc = srcUasset.subarray(origCanCastExp.startOff + 44, origCanCastExp.startOff + 84);
  const origClsMisc = srcUasset.subarray(origClsExp.startOff + 44, origClsExp.startOff + 84);
  const origCdoMisc = srcUasset.subarray(origCdoExp.startOff + 44, origCdoExp.startOff + 84);
  const origFnObjFlags = srcUasset.readUInt32LE(origCanCastExp.startOff + 24);
  const origClsObjFlags = srcUasset.readUInt32LE(origClsExp.startOff + 24);
  const origCdoObjFlags = srcUasset.readUInt32LE(origCdoExp.startOff + 24);

  // Build new NameMap, ImportMap, ExportMap, DependsMap, AssetRegistryData, PreloadDependencies
  const summaryBytes = Buffer.from(srcUasset.subarray(0, s.nameOffset));
  const origNameBytes = srcUasset.subarray(s.nameOffset, s.nameEndOffset);
  const newNameBuf = Buffer.concat([origNameBytes, addedNamesWriter.toBuffer()]);

  const impWriter = new Writer();
  for (const imp of imports) {
    impWriter.i32(imp.classPkgIdx); impWriter.i32(imp.classPkgNum);
    impWriter.i32(imp.classNameIdx); impWriter.i32(imp.classNameNum);
    impWriter.i32(imp.outerIdx);
    impWriter.i32(imp.objNameIdx); impWriter.i32(imp.objNameNum);
  }
  const newImpBuf = impWriter.toBuffer();

  const newExportCount = 4;
  const newDependsBuf = Buffer.alloc(newExportCount * 4, 0);
  const newAssetRegBuf = Buffer.alloc(4, 0);
  const pdepWriter = new Writer();
  for (const dIdx of preloadDeps) pdepWriter.i32(dIdx);
  const newPdepBuf = pdepWriter.toBuffer();

  const newImportOffset = s.nameOffset + newNameBuf.length;
  const newExportOffset = newImportOffset + newImpBuf.length;
  const newDependsOffset = newExportOffset + newExportCount * 104;
  const newAssetRegOffset = newDependsOffset + newDependsBuf.length;
  const newPreloadDepOffset = newAssetRegOffset + newAssetRegBuf.length;
  const newTotalHeaderSize = newPreloadDepOffset + newPdepBuf.length;

  const expDefs = [
    { cls: impClsFunction, sup: impFnCanCast, tmpl: impDefFunction, out: EXP_CLASS, nameIdx: ensureName("CanCast"), flags: origFnObjFlags, misc: origFnMisc },
    { cls: impClsFunction, sup: impFnOnCast, tmpl: impDefFunction, out: EXP_CLASS, nameIdx: nmOnCast, flags: origFnObjFlags, misc: origFnMisc },
    { cls: impClsBPGC, sup: impClsTotemSpell, tmpl: impDefBPGC, out: 0, nameIdx: ensureName("TS_Intimidate_C"), flags: origClsObjFlags, misc: origClsMisc },
    { cls: EXP_CLASS, sup: 0, tmpl: impDefTotemSpell, out: 0, nameIdx: ensureName("Default__TS_Intimidate_C"), flags: origCdoObjFlags, misc: origCdoMisc },
  ];

  const expWriter = new Writer();
  let curSerialOff = newTotalHeaderSize;
  for (let i = 0; i < newExportCount; i++) {
    const ed = expDefs[i];
    const sz = exportPayloads[i].length;
    const dm = expDepMeta[i];
    expWriter.i32(ed.cls);
    expWriter.i32(ed.sup);
    expWriter.i32(ed.tmpl);
    expWriter.i32(ed.out);
    expWriter.i32(ed.nameIdx); expWriter.i32(0);
    expWriter.u32(ed.flags);
    expWriter.i64(sz);
    expWriter.i64(curSerialOff);
    expWriter.push(ed.misc);
    expWriter.i32(dm.firstIdx);
    expWriter.i32(dm.sbs);
    expWriter.i32(dm.cbs);
    expWriter.i32(dm.sbc);
    expWriter.i32(dm.cbc);
    curSerialOff += sz;
  }
  const newExpBuf = expWriter.toBuffer();

  // Patch FPackageFileSummary offsets & counts
  summaryBytes.writeInt32LE(newTotalHeaderSize, s.offTotalHeaderSize);
  summaryBytes.writeInt32LE(names.length, s.offNameCount);
  summaryBytes.writeInt32LE(newExportCount, s.offExportOffset - 4);
  summaryBytes.writeInt32LE(newExportOffset, s.offExportOffset);
  summaryBytes.writeInt32LE(imports.length, s.offImportCount);
  summaryBytes.writeInt32LE(newImportOffset, s.offImportOffset);
  summaryBytes.writeInt32LE(newDependsOffset, s.offDependsOffset);
  summaryBytes.writeInt32LE(newAssetRegOffset, s.offAssetRegOffset);
  summaryBytes.writeBigInt64LE(BigInt(newTotalHeaderSize + outUexp.length - 4), s.offBulkDataStartOffset);
  summaryBytes.writeInt32LE(preloadDeps.length, s.offPreloadDepOffset - 4);
  summaryBytes.writeInt32LE(newPreloadDepOffset, s.offPreloadDepOffset);
  const genCountOff = s.offThumbOffset + 4 + 16;
  if (summaryBytes.readInt32LE(genCountOff) >= 1) {
    summaryBytes.writeInt32LE(newExportCount, genCountOff + 4);
    summaryBytes.writeInt32LE(names.length, genCountOff + 8);
  }

  const outUasset = Buffer.concat([summaryBytes, newNameBuf, newImpBuf, newExpBuf, newDependsBuf, newAssetRegBuf, newPdepBuf]);
  if (outUasset.length !== newTotalHeaderSize) {
    throw new Error(`Header size mismatch: actual=${outUasset.length} expected=${newTotalHeaderSize}`);
  }
  parseUAssetSummary(outUasset);
  return { uasset: outUasset, uexp: outUexp, importsCount: imports.length, exportsCount: newExportCount, preloadDepsCount: preloadDeps.length };
}

// ============================================================================
// 2C. Shrink Server-Only Inline PF_B8G8R8A8 UTexture2D to 2x2 (16B pixels)
//     Dedicated server runs with -nullrhi and never renders skill icons;
//     keeping valid 2x2 stub textures avoids any LogStreaming errors while
//     shrinking embedded server assets by >3.5 MB raw (~900 KB compressed).
// ============================================================================

function shrinkServerInlineTextureTo2x2(srcUasset, srcUexp) {
  const s = parseUAssetSummary(srcUasset);
  if (s.exports.length !== 1) {
    throw new Error(`Expected single-export Texture2D, got ${s.exports.length}`);
  }
  const pfMarker = Buffer.from("PF_B8G8R8A8\0", "ascii");
  const pfPos = srcUexp.indexOf(pfMarker);
  if (pfPos < 24) {
    throw new Error("PF_B8G8R8A8 pixel format marker not found in Texture2D uexp");
  }
  const preOff = pfPos - 24;
  const r = new Reader(srcUexp, preOff);
  const skipOff = r.i64();
  const origW = r.i32();
  const origH = r.i32();
  r.i32(); // PackedData
  const fmt = r.fstr();
  if (fmt !== "PF_B8G8R8A8") throw new Error(`Unexpected pixel format: ${fmt}`);
  r.i32(); // FirstMipToSerialize
  const numMips = r.i32();
  const bCooked = r.i32();
  if (numMips !== 1 || bCooked !== 1) {
    throw new Error(`Expected 1 cooked inline mip, got numMips=${numMips} bCooked=${bCooked}`);
  }
  r.u32(); // BulkDataFlags
  const elemCount = r.i32();
  const sizeOnDisk = r.i32();
  r.i64(); // BulkDataOffsetInFile
  if (elemCount !== sizeOnDisk || sizeOnDisk < 16) {
    throw new Error(`Unexpected inline bulk size: elem=${elemCount} disk=${sizeOnDisk}`);
  }
  const dataStart = r.off;
  const tailStart = dataStart + sizeOnDisk;
  const newPixelBytes = 16; // 2 * 2 * 4 (BGRA)
  const deltaUexp = newPixelBytes - sizeOnDisk;

  const head = Buffer.from(srcUexp.subarray(0, dataStart));
  // Update ImportedSize IntPoint property if present in tagged properties before preOff
  const pr = new Reader(head, 0);
  while (pr.off < preOff) {
    const ni = pr.i32(); pr.i32();
    const pname = s.names[ni];
    if (pname === "None") break;
    const ti = pr.i32(); pr.i32();
    const tname = s.names[ti];
    const sz = pr.i32(); pr.i32();
    if (tname === "StructProperty") { pr.i32(); pr.i32(); pr.bytes(16); }
    else if (tname === "EnumProperty" || tname === "ByteProperty") { pr.i32(); pr.i32(); }
    else if (tname === "BoolProperty") { pr.u8(); if (pr.u8()) pr.bytes(16); continue; }
    else if (tname === "ArrayProperty" || tname === "SetProperty") { pr.i32(); pr.i32(); }
    else if (tname === "MapProperty") { pr.i32(); pr.i32(); pr.i32(); pr.i32(); }
    if (pr.u8()) pr.bytes(16);
    const valOff = pr.off;
    pr.bytes(sz);
    if (pname === "ImportedSize" && sz === 8) {
      head.writeInt32LE(2, valOff);
      head.writeInt32LE(2, valOff + 4);
    }
  }

  head.writeBigInt64LE(skipOff + BigInt(deltaUexp), preOff);
  head.writeInt32LE(2, preOff + 8);
  head.writeInt32LE(2, preOff + 12);
  head.writeInt32LE(newPixelBytes, preOff + 52);
  head.writeInt32LE(newPixelBytes, preOff + 56);

  const tail = Buffer.from(srcUexp.subarray(tailStart));
  tail.writeInt32LE(2, 0);
  tail.writeInt32LE(2, 4);

  const outUexp = Buffer.concat([head, Buffer.alloc(newPixelBytes, 0), tail]);
  const outUasset = Buffer.from(srcUasset);
  outUasset.writeBigInt64LE(BigInt(s.exports[0].serialSize + deltaUexp), s.exports[0].serialSizeOff);
  outUasset.writeBigInt64LE(BigInt(s.bulkDataStartOffset + deltaUexp), s.offBulkDataStartOffset);

  if (s.exports[0].serialSize + deltaUexp !== outUexp.length - 4) {
    throw new Error("Shrunk Texture2D serialSize mismatch");
  }
  return { uasset: outUasset, uexp: outUexp, origDims: `${origW}x${origH}`, savedBytes: -deltaUexp };
}

// ============================================================================
// 2D. Replace Embedded OGG Vorbis Payload Inside a Cooked UE 4.26.1 USoundWave
// ============================================================================

function parseOggVorbisMeta(oggBuf) {
  if (!Buffer.isBuffer(oggBuf) || oggBuf.length < 58 || oggBuf.subarray(0, 4).toString("ascii") !== "OggS") {
    throw new Error("Invalid Ogg Vorbis stream: missing OggS header");
  }
  const firstSegments = oggBuf.readUInt8(26);
  const idOff = 27 + firstSegments;
  if (
    idOff + 16 > oggBuf.length ||
    oggBuf[idOff] !== 0x01 ||
    oggBuf.subarray(idOff + 1, idOff + 7).toString("ascii") !== "vorbis"
  ) {
    throw new Error("Invalid Ogg Vorbis stream: missing identification header");
  }
  const channels = oggBuf.readUInt8(idOff + 11);
  const sampleRate = oggBuf.readUInt32LE(idOff + 12);

  let off = 0;
  let totalFrames = 0;
  let sawEos = false;
  while (off + 27 <= oggBuf.length && oggBuf.subarray(off, off + 4).toString("ascii") === "OggS") {
    const headerType = oggBuf.readUInt8(off + 5);
    const granule = oggBuf.readBigInt64LE(off + 6);
    const segCount = oggBuf.readUInt8(off + 26);
    if (off + 27 + segCount > oggBuf.length) {
      throw new Error(`Truncated OggS segment table at offset ${off}`);
    }
    let bodyLen = 0;
    for (let i = 0; i < segCount; i++) bodyLen += oggBuf.readUInt8(off + 27 + i);
    if (off + 27 + segCount + bodyLen > oggBuf.length) {
      throw new Error(`Truncated OggS page body at offset ${off}`);
    }
    if (granule >= 0n) {
      const frames = Number(granule);
      if (frames > totalFrames) totalFrames = frames;
    }
    off += 27 + segCount + bodyLen;
    if ((headerType & 0x04) !== 0) {
      sawEos = true;
      break;
    }
  }
  if (!sawEos || off !== oggBuf.length || channels <= 0 || sampleRate <= 0 || totalFrames <= 0) {
    throw new Error(
      `Invalid Ogg Vorbis stream metadata (eos=${sawEos}, consumed=${off}/${oggBuf.length}, sr=${sampleRate}, ch=${channels}, frames=${totalFrames})`,
    );
  }
  return { sampleRate, channels, totalFrames };
}

function patchSoundWaveOgg(srcUasset, srcUexp, oggBuf, sampleRate, channels, totalFrames) {
  const s = parseUAssetSummary(srcUasset);
  if (s.exports.length !== 1) {
    throw new Error(`Expected single-export SoundWave, got ${s.exports.length}`);
  }
  const oggStart = srcUexp.indexOf(Buffer.from("OggS", "ascii"));
  if (oggStart < 40) {
    throw new Error(`OggS marker not found in SoundWave uexp (off=${oggStart})`);
  }
  const elemCountOff = oggStart - 16;
  const sizeOnDiskOff = oggStart - 12;
  const offsetInFileOff = oggStart - 8;
  const origElemCount = srcUexp.readInt32LE(elemCountOff);
  const origSizeOnDisk = srcUexp.readInt32LE(sizeOnDiskOff);
  if (origElemCount !== origSizeOnDisk || oggStart + origSizeOnDisk > srcUexp.length - 4) {
    throw new Error(`Unexpected SoundWave bulk header: elem=${origElemCount}, disk=${origSizeOnDisk}`);
  }

  const head = Buffer.from(srcUexp.subarray(0, oggStart));
  const durationSec = totalFrames / sampleRate;
  // Update tagged properties (NumChannels, SampleRate, Duration, TotalSamples)
  const pr = new Reader(head, 0);
  while (pr.off < oggStart) {
    const ni = pr.i32(); pr.i32();
    const pname = s.names[ni];
    if (pname === "None") break;
    const ti = pr.i32(); pr.i32();
    const tname = s.names[ti];
    const sz = pr.i32(); pr.i32();
    if (tname === "StructProperty") { pr.i32(); pr.i32(); pr.bytes(16); }
    else if (tname === "EnumProperty" || tname === "ByteProperty") { pr.i32(); pr.i32(); }
    else if (tname === "BoolProperty") { pr.u8(); if (pr.u8()) pr.bytes(16); continue; }
    else if (tname === "ArrayProperty" || tname === "SetProperty") { pr.i32(); pr.i32(); }
    else if (tname === "MapProperty") { pr.i32(); pr.i32(); pr.i32(); pr.i32(); }
    if (pr.u8()) pr.bytes(16);
    const valOff = pr.off;
    pr.bytes(sz);
    if (pname === "NumChannels" && tname === "IntProperty") head.writeInt32LE(channels, valOff);
    else if (pname === "SampleRate" && tname === "IntProperty") head.writeInt32LE(sampleRate, valOff);
    else if (pname === "Duration" && tname === "FloatProperty") head.writeFloatLE(durationSec, valOff);
    else if (pname === "TotalSamples" && tname === "FloatProperty") head.writeFloatLE(totalFrames, valOff);
  }

  head.writeInt32LE(oggBuf.length, elemCountOff);
  head.writeInt32LE(oggBuf.length, sizeOnDiskOff);
  head.writeBigInt64LE(BigInt(s.totalHeaderSize + oggStart), offsetInFileOff);

  // Preserve tail (CompressedDataGuid + PACKAGE_FILE_TAG), refreshing GUID deterministically from audio bytes
  const tail = Buffer.from(srcUexp.subarray(oggStart + origSizeOnDisk));
  if (tail.length === 20) {
    sha1(oggBuf).subarray(0, 16).copy(tail, 0);
  }

  const outUexp = Buffer.concat([head, oggBuf, tail]);
  const deltaUexp = outUexp.length - srcUexp.length;
  const outUasset = Buffer.from(srcUasset);
  outUasset.writeBigInt64LE(BigInt(s.exports[0].serialSize + deltaUexp), s.exports[0].serialSizeOff);
  outUasset.writeBigInt64LE(BigInt(s.bulkDataStartOffset + deltaUexp), s.offBulkDataStartOffset);

  if (s.exports[0].serialSize + deltaUexp !== outUexp.length - 4) {
    throw new Error(`Patched SoundWave serialSize mismatch: ${s.exports[0].serialSize + deltaUexp} != ${outUexp.length - 4}`);
  }
  return { uasset: outUasset, uexp: outUexp, durationSec };
}

// ============================================================================
// 3. Build DT_ThrallMessages.{uasset,uexp} (7 Vanilla StringTable + 8th JP Message)
// ============================================================================

function buildThrallMessagesAsset(templateDataAssetUasset) {
  // Reuse the exact 193-byte UE 4.26.1 FPackageFileSummary skeleton from DT_BombMice.uasset
  const ts = parseUAssetSummary(templateDataAssetUasset);
  const summarySkeleton = Buffer.from(templateDataAssetUasset.subarray(0, ts.nameOffset));

  const names = [
    "/Game/Blueprints/UI/HUD/ThrallMessaging/DT_ThrallMessages",
    "/Script/CoreUObject",
    "/Script/DreadHunger",
    "ArrayProperty",
    "Class",
    "Default__DH_ThrallMessagesDataAsset",
    "DH_ThrallMessagesDataAsset",
    "DT_ThrallMessages",
    "Game",
    "LongDescription",
    "Messages",
    "None",
    "Package",
    "ShortDescription",
    "StructProperty",
    "TextProperty",
    "ThrallMessageData",
  ];
  const nIdx = (str) => {
    const i = names.indexOf(str);
    if (i < 0) throw new Error(`Missing FName in DT_ThrallMessages: ${str}`);
    return i;
  };

  // Serialize .uexp: Messages ArrayProperty<StructProperty<ThrallMessageData>>
  const structsWriter = new Writer();
  for (const entry of THRALL_MESSAGES_ENTRIES) {
    const shortBuf = entry.kind === "table"
      ? encodeFTextStringTable(nIdx("Game"), entry.shortKey)
      : encodeFTextBase(entry.shortKey, entry.shortText);
    const longBuf = entry.kind === "table"
      ? encodeFTextStringTable(nIdx("Game"), entry.longKey)
      : encodeFTextBase(entry.longKey, entry.longText);

    // ShortDescription (TextProperty)
    structsWriter.i32(nIdx("ShortDescription")); structsWriter.i32(0);
    structsWriter.i32(nIdx("TextProperty")); structsWriter.i32(0);
    structsWriter.i32(shortBuf.length); structsWriter.i32(0);
    structsWriter.u8(0);
    structsWriter.push(shortBuf);

    // LongDescription (TextProperty)
    structsWriter.i32(nIdx("LongDescription")); structsWriter.i32(0);
    structsWriter.i32(nIdx("TextProperty")); structsWriter.i32(0);
    structsWriter.i32(longBuf.length); structsWriter.i32(0);
    structsWriter.u8(0);
    structsWriter.push(longBuf);

    // Struct None terminator
    structsWriter.i32(nIdx("None")); structsWriter.i32(0);
  }
  const allStructsBuf = structsWriter.toBuffer();

  // Inner StructProperty tag inside ArrayProperty
  const arrayBody = new Writer();
  arrayBody.i32(THRALL_MESSAGES_ENTRIES.length);
  arrayBody.i32(nIdx("Messages")); arrayBody.i32(0);
  arrayBody.i32(nIdx("StructProperty")); arrayBody.i32(0);
  arrayBody.i32(allStructsBuf.length); arrayBody.i32(0);
  arrayBody.i32(nIdx("ThrallMessageData")); arrayBody.i32(0);
  arrayBody.push(Buffer.alloc(16, 0)); // StructGuid = 0
  arrayBody.u8(0); // HasPropertyGuid = 0
  arrayBody.push(allStructsBuf);
  const arrayBodyBuf = arrayBody.toBuffer();

  const uexpWriter = new Writer();
  // Outer Messages ArrayProperty tag
  uexpWriter.i32(nIdx("Messages")); uexpWriter.i32(0);
  uexpWriter.i32(nIdx("ArrayProperty")); uexpWriter.i32(0);
  uexpWriter.i32(arrayBodyBuf.length); uexpWriter.i32(0);
  uexpWriter.i32(nIdx("StructProperty")); uexpWriter.i32(0);
  uexpWriter.u8(0); // HasPropertyGuid = 0
  uexpWriter.push(arrayBodyBuf);
  // Export None + bSerializeGuid(0) + PACKAGE_FILE_TAG
  uexpWriter.i32(nIdx("None")); uexpWriter.i32(0);
  uexpWriter.u32(0);
  uexpWriter.u32(0x9e2a83c1);
  const outUexp = uexpWriter.toBuffer();
  const exportSerialSize = outUexp.length - 4;

  // Serialize NameMap
  const nameWriter = new Writer();
  for (const str of names) {
    nameWriter.fstrAscii(str);
    nameWriter.u16(ueFNameNonCaseHash(str));
    nameWriter.u16(ueFNameCaseHash(str));
  }
  const nameBuf = nameWriter.toBuffer();

  // Serialize ImportMap (3 entries: Class DH_ThrallMessagesDataAsset, CDO, Package /Script/DreadHunger)
  const importWriter = new Writer();
  const imports = [
    // [-1] Class DH_ThrallMessagesDataAsset (outer = -3)
    [nIdx("/Script/CoreUObject"), nIdx("Class"), -3, nIdx("DH_ThrallMessagesDataAsset")],
    // [-2] DH_ThrallMessagesDataAsset Default__DH_ThrallMessagesDataAsset (outer = -3)
    [nIdx("/Script/DreadHunger"), nIdx("DH_ThrallMessagesDataAsset"), -3, nIdx("Default__DH_ThrallMessagesDataAsset")],
    // [-3] Package /Script/DreadHunger (outer = 0)
    [nIdx("/Script/CoreUObject"), nIdx("Package"), 0, nIdx("/Script/DreadHunger")],
  ];
  for (const [cp, cn, ou, on] of imports) {
    importWriter.i32(cp); importWriter.i32(0);
    importWriter.i32(cn); importWriter.i32(0);
    importWriter.i32(ou);
    importWriter.i32(on); importWriter.i32(0);
  }
  const importBuf = importWriter.toBuffer();

  const importOffset = summarySkeleton.length + nameBuf.length;
  const exportOffset = importOffset + importBuf.length;
  const dependsOffset = exportOffset + 104;
  const assetRegOffset = dependsOffset + 4;
  const preloadDepOffset = assetRegOffset + 4;
  const totalHeaderSize = preloadDepOffset + 2 * 4; // 2 preload deps: [-1, -2]

  // Serialize Export[0] (104 bytes)
  const expWriter = new Writer();
  expWriter.i32(-1); // ClassIndex = DH_ThrallMessagesDataAsset
  expWriter.i32(0);  // SuperIndex
  expWriter.i32(-2); // TemplateIndex = Default__DH_ThrallMessagesDataAsset
  expWriter.i32(0);  // OuterIndex
  expWriter.i32(nIdx("DT_ThrallMessages")); expWriter.i32(0);
  expWriter.u32(0x0000000b); // RF_Public | RF_Standalone | RF_Transactional
  expWriter.i64(exportSerialSize);
  expWriter.i64(totalHeaderSize);
  expWriter.i32(0); // bForcedExport
  expWriter.i32(0); // bNotForClient
  expWriter.i32(0); // bNotForServer
  expWriter.push(Buffer.alloc(16, 0)); // PackageGuid
  expWriter.u32(0); // PackageFlags
  expWriter.i32(1); // bNotAlwaysLoadedForEditorGame
  expWriter.i32(1); // bIsAsset
  expWriter.i32(0); // FirstExportDependency
  expWriter.i32(0); // SerializationBeforeSerializationDependencies
  expWriter.i32(0); // CreateBeforeSerializationDependencies
  expWriter.i32(2); // SerializationBeforeCreateDependencies ([-1, -2])
  expWriter.i32(0); // CreateBeforeCreateDependencies
  const exportBuf = expWriter.toBuffer();
  if (exportBuf.length !== 104) throw new Error(`Bad export size: ${exportBuf.length}`);

  // Depends (4B=0), AssetReg (4B=0), PreloadDeps ([-1, -2])
  const tailWriter = new Writer();
  tailWriter.i32(0); // Depends[0] count = 0
  tailWriter.i32(0); // AssetRegistryData count = 0
  tailWriter.i32(-1);
  tailWriter.i32(-2);
  const tailBuf = tailWriter.toBuffer();

  // Patch FPackageFileSummary
  const summary = Buffer.from(summarySkeleton);
  // Write a deterministic fresh GUID for DT_ThrallMessages
  const guidHash = sha1(Buffer.from("DH_JP_DT_ThrallMessages_V1")).subarray(0, 16);
  // Locate GUID offset: right after ThumbnailOffset (offThumbOffset + 4)
  guidHash.copy(summary, ts.offThumbOffset + 4);
  summary.writeInt32LE(totalHeaderSize, ts.offTotalHeaderSize);
  summary.writeInt32LE(names.length, ts.offNameCount);
  summary.writeInt32LE(exportOffset, ts.offExportOffset);
  summary.writeInt32LE(imports.length, ts.offImportCount);
  summary.writeInt32LE(importOffset, ts.offImportOffset);
  summary.writeInt32LE(dependsOffset, ts.offDependsOffset);
  summary.writeInt32LE(assetRegOffset, ts.offAssetRegOffset);
  summary.writeBigInt64LE(BigInt(totalHeaderSize + exportSerialSize), ts.offBulkDataStartOffset);
  // PreloadDependencyCount is 4 bytes before offPreloadDepOffset
  summary.writeInt32LE(2, ts.offPreloadDepOffset - 4);
  summary.writeInt32LE(preloadDepOffset, ts.offPreloadDepOffset);

  const outUasset = Buffer.concat([summary, nameBuf, importBuf, exportBuf, tailBuf]);
  if (outUasset.length !== totalHeaderSize) {
    throw new Error(`DT_ThrallMessages header mismatch: ${outUasset.length} != ${totalHeaderSize}`);
  }
  return { uasset: outUasset, uexp: outUexp };
}

// ============================================================================
// 4. UE4 Pak v11 Writer (Zlib compressed, unencrypted, exact UnrealPak v11 layout)
// ============================================================================

function writePakV11(outPakPath, filesMap, mountPoint = "../../../DreadHunger/Content/") {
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

  const pathHashSeed = 0x44485350n;
  const phWriter = new Writer();
  phWriter.i32(entryMetas.length);
  for (const m of entryMetas) {
    phWriter.u64(uePakFnv64(m.relPath, pathHashSeed));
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
  primaryPrefix.u64(pathHashSeed);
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

// ============================================================================
// Main Pipeline
// ============================================================================

function main() {
  console.log("Opening read-only reference paks...");
  const cliPak = openPak(CLI_PAK_PATH);
  const srvPak = openPak(SRV_PAK_PATH);

  // 5 complete non-Wendigo mod spells (uses vanilla game rat model — zero Characters/Rat overrides!)
  const SPELL_PREFIXES = [
    "Mods/TotemSpells/Teleport/",
    "Mods/TotemSpells/BombMice/",
    "Mods/TotemSpells/BoomShip/",
    "Mods/TotemSpells/Intimidate/",
    "Mods/TotemSpells/Transfer/",
  ];
  const GRIMOIRE_FILES = [
    "Blueprints/Game/Lobby/Grimoire/BP_Grimoire.uasset",
    "Blueprints/Game/Lobby/Grimoire/BP_Grimoire.uexp",
  ];

  // 1. Clean BP_DreadGameInstance (8 vanilla roles + 10 spells = 5 vanilla + 5 mod spells)
  const cleanGI = buildCleanGameInstance(
    readPakFile(cliPak, "Blueprints/Game/BP_DreadGameInstance.uasset"),
    readPakFile(cliPak, "Blueprints/Game/BP_DreadGameInstance.uexp"),
  );
  console.log("Cleaned BP_DreadGameInstance:");
  console.log(`  PlayerRoleList (${cleanGI.summary.rolesCount}):`, cleanGI.summary.roleNames.join(", "));
  console.log(`  ThrallSpells   (${cleanGI.summary.spellsCount}):`, cleanGI.summary.spellNames.join(", "));

  // 2. Build Japanese DT_ThrallMessages (7 vanilla StringTable + 8th Japanese energy request)
  const dtBombMiceTemplate = readPakFile(srvPak, "Mods/TotemSpells/BombMice/DT_BombMice.uasset");
  const thrallMsgs = buildThrallMessagesAsset(dtBombMiceTemplate);
  console.log(`Built DT_ThrallMessages (${THRALL_MESSAGES_ENTRIES.length} entries, uasset=${thrallMsgs.uasset.length}B, uexp=${thrallMsgs.uexp.length}B)`);

  // 3. Assemble CLIENT files (spells + cleaned GameInstance + Grimoire + ThrallMessages ONLY)
  const clientFiles = new Map();
  clientFiles.set("Blueprints/Game/BP_DreadGameInstance.uasset", cleanGI.uasset);
  clientFiles.set("Blueprints/Game/BP_DreadGameInstance.uexp", cleanGI.uexp);
  clientFiles.set("Blueprints/UI/HUD/ThrallMessaging/DT_ThrallMessages.uasset", thrallMsgs.uasset);
  clientFiles.set("Blueprints/UI/HUD/ThrallMessaging/DT_ThrallMessages.uexp", thrallMsgs.uexp);
  for (const k of GRIMOIRE_FILES) {
    clientFiles.set(k, readPakFile(cliPak, k));
  }
  for (const k of [...cliPak.map.keys()].sort()) {
    if (SPELL_PREFIXES.some((pfx) => k.startsWith(pfx))) {
      clientFiles.set(k, readPakFile(cliPak, k));
    }
  }

  // 4. Apply Japanese localization + Cooldown/Duration/OnlineCode/Targeting/Bool patches to ALL 5 client spells
  for (const [base, spec] of Object.entries(SPELL_CDO_PATCHES)) {
    const cliPatched = patchSpellCDO(clientFiles.get(`${base}.uasset`), clientFiles.get(`${base}.uexp`), spec);
    clientFiles.set(`${base}.uasset`, cliPatched.uasset);
    clientFiles.set(`${base}.uexp`, cliPatched.uexp);
    console.log(`  [JP CDO] ${base}: "${spec.friendlyName}" (${spec.cooldownTime ?? "keep"}s${spec.onlineCode ? `, OnlineCode=${spec.onlineCode}` : ""}${spec.targetingType ? `, TT=${spec.targetingType}` : ""})`);
  }

  // 4B. Fix TS_Intimidate import class mismatch (DH_CharacterMovementComponent -> DH_HumanMovementComponent),
  //     synthesize client-only every-frame BP_IntimidateWatcher (AActor with ReceiveTick),
  //     and inject CDO-safe TS_Intimidate::OnCast(WorldContext) to spawn/refresh the watcher.
  {
    const uaKey = "Mods/TotemSpells/Intimidate/TS_Intimidate.uasset";
    const ueKey = "Mods/TotemSpells/Intimidate/TS_Intimidate.uexp";
    const wUaKey = "Mods/TotemSpells/Intimidate/BP_IntimidateWatcher.uasset";
    const wUeKey = "Mods/TotemSpells/Intimidate/BP_IntimidateWatcher.uexp";
    const fixedImportUasset = renameUAssetFName(clientFiles.get(uaKey), "DH_CharacterMovementComponent", "DH_HumanMovementComponent");
    console.log("  [FIX IMPORT] TS_Intimidate: DH_CharacterMovementComponent -> DH_HumanMovementComponent");
    const watcher = buildIntimidateWatcherAsset(fixedImportUasset);
    clientFiles.set(wUaKey, watcher.uasset);
    clientFiles.set(wUeKey, watcher.uexp);
    console.log(
      `  [CLIENT BP]  BP_IntimidateWatcher: built every-frame AActor watcher (uasset=${watcher.uasset.length}B, uexp=${watcher.uexp.length}B, imps=${watcher.importsCount}, exps=${watcher.exportsCount}, pdeps=${watcher.preloadDepsCount})`,
    );
    const disarmed = injectIntimidateClientDisarm(fixedImportUasset, clientFiles.get(ueKey));
    clientFiles.set(uaKey, disarmed.uasset);
    clientFiles.set(ueKey, disarmed.uexp);
    console.log(
      `  [CLIENT BP]  TS_Intimidate: injected CDO-safe OnCast -> BP_IntimidateWatcher (uasset=${disarmed.uasset.length}B, uexp=${disarmed.uexp.length}B, imps=${disarmed.importsCount}, exps=${disarmed.exportsCount}, pdeps=${disarmed.preloadDepsCount})`,
    );
  }

  // 4C. Embed TS_Transfer cast OGG Vorbis SFX into Mods/TotemSpells/Transfer/Transfer_cast
  //     (dynamically parses sampleRate/channels/totalFrames from Transfer_cast.ogg;
  //      keeps TS_Transfer.uasset native USoundWave CastSound import intact — identical architecture to Intimidate/BoomShip).
  {
    const oggBuf = fs.readFileSync(TRANSFER_SFX_OGG_PATH);
    const oggMeta = parseOggVorbisMeta(oggBuf);
    const patchedSfx = patchSoundWaveOgg(
      clientFiles.get("Mods/TotemSpells/Transfer/Transfer_cast.uasset"),
      clientFiles.get("Mods/TotemSpells/Transfer/Transfer_cast.uexp"),
      oggBuf,
      oggMeta.sampleRate,
      oggMeta.channels,
      oggMeta.totalFrames,
    );
    clientFiles.set("Mods/TotemSpells/Transfer/Transfer_cast.uasset", patchedSfx.uasset);
    clientFiles.set("Mods/TotemSpells/Transfer/Transfer_cast.uexp", patchedSfx.uexp);
    console.log(
      `  [CUSTOM SOUND] TS_Transfer: Transfer_cast USoundWave <- Transfer_cast.ogg (${oggBuf.length}B, ${oggMeta.sampleRate}Hz ${oggMeta.channels}ch, ${oggMeta.totalFrames} frames / ${patchedSfx.durationSec.toFixed(6)}s)`,
    );
  }

  // 5. Write client unpacked raw files + pack client .pak + .sig
  fs.rmSync(OUT_CLIENT_UNPACKED_DIR, { recursive: true, force: true });
  let clientUnpackedBytes = 0;
  for (const [relPath, buf] of clientFiles.entries()) {
    const dst = path.join(OUT_CLIENT_UNPACKED_DIR, ...relPath.split("/"));
    fs.mkdirSync(path.dirname(dst), { recursive: true });
    fs.writeFileSync(dst, buf);
    clientUnpackedBytes += buf.length;
  }

  const clientPakBuf = writePakV11(OUT_CLIENT_PAK, clientFiles, "../../../DreadHunger/Content/");
  const sigBuf = fs.readFileSync(OFFICIAL_SIG_PATH);
  fs.writeFileSync(OUT_CLIENT_SIG, sigBuf);

  // Round-trip verify client pak
  const verifyPak = openPak(OUT_CLIENT_PAK);
  if (verifyPak.map.size !== clientFiles.size) throw new Error("Pak verify count mismatch");
  for (const [k, expected] of clientFiles.entries()) {
    const actual = readPakFile(verifyPak, k);
    if (!actual.equals(expected)) throw new Error(`Round-trip mismatch: ${k}`);
  }
  fs.closeSync(verifyPak.fd);

  fs.closeSync(cliPak.fd);
  fs.closeSync(srvPak.fd);

  console.log("\n=== BUILD COMPLETE & ROUND-TRIP VERIFIED (Option C Zero-Asset Server) ===");
  console.log(`Client Raw : ${OUT_CLIENT_UNPACKED_DIR} (${clientFiles.size} files, ${(clientUnpackedBytes / (1024 * 1024)).toFixed(2)} MB)`);
  console.log(`Client PAK : ${OUT_CLIENT_PAK} (${clientPakBuf.length} B / ${(clientPakBuf.length / (1024 * 1024)).toFixed(2)} MB, SHA-256: ${sha256Hex(clientPakBuf)})`);
  console.log(`Client SIG : ${OUT_CLIENT_SIG} (${sigBuf.length} B)`);
  console.log("Server Assets: NONE (pure-JS runtime UClass synthesis in カスタムスペル_*.js 6-script bundle)");
}

main();
