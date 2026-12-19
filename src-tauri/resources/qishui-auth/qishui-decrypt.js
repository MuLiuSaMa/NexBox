'use strict';
// 汽水音乐 VIP 全曲解密（方案二）。
// 用本机 SodaMusic 的 bdms.node 签名请求 track_v2，取 encrypt_info.spade_a，
// 下载加密流并用 AES-128-CTR 逐 sample 解密（对照 Mineradio qishui-audio-decryptor），
// 输出明文 M4A/FLAC 到临时目录，stdout 返回 { ok, path, extension, level, duration }。
// 用法：node qishui-decrypt.cjs <payload.json>

const fs = require('fs');
const https = require('https');
const http = require('http');
const crypto = require('crypto');
const path = require('path');

// ===================== Mp4Box =====================
class Mp4Box {
  constructor({ size, type, offset, data }) { this.size = size; this.type = type; this.offset = offset; this.data = data; }
  isEmpty() { return this.size === 0; }
  static fromBuffer(buffer, offset) {
    if (!Buffer.isBuffer(buffer) || offset + 8 > buffer.length) return new Mp4Box({ size: 0, type: '', offset: 0, data: Buffer.alloc(0) });
    const size = buffer.readUInt32BE(offset);
    const type = buffer.subarray(offset + 4, offset + 8).toString('ascii');
    const end = size >= 8 && offset + size <= buffer.length ? offset + size : buffer.length;
    return new Mp4Box({ size: end - offset, type, offset, data: buffer.subarray(offset + 8, end) });
  }
  static findBox(buffer, boxType, offset = 0, end = buffer.length) {
    let position = offset;
    while (position < end) {
      if (position + 8 > end) break;
      const size = buffer.readUInt32BE(position);
      if (size < 8 || position + size > end) break;
      const type = buffer.subarray(position + 4, position + 8).toString('ascii');
      if (type === boxType) return Mp4Box.fromBuffer(buffer, position);
      position += size;
    }
    return new Mp4Box({ size: 0, type: '', offset: 0, data: Buffer.alloc(0) });
  }
}

// ===================== decrypt utils =====================
function bitCount(value) { let c = value; c = c - ((c >> 1) & 0x55555555); c = (c & 0x33333333) + ((c >> 2) & 0x33333333); return (((c + (c >> 4)) & 0x0f0f0f0f) * 0x01010101) >> 24; }
function decodeBase36(charCode) { if (charCode >= 48 && charCode <= 57) return charCode - 48; if (charCode >= 97 && charCode <= 122) return charCode - 97 + 10; return 0xff; }
function decryptSpadeInner(spadeKey) {
  const result = Buffer.from(spadeKey);
  const working = Buffer.alloc(spadeKey.length + 2);
  working[0] = 0xfa; working[1] = 0x55; spadeKey.copy(working, 2);
  for (let index = 0; index < result.length; index += 1) {
    let value = (spadeKey[index] ^ working[index]) - bitCount(index) - 21;
    while (value < 0) value += 0xff;
    result[index] = value & 0xff;
  }
  return result;
}
function decryptSpade(spadeKeyBytes) {
  if (!Buffer.isBuffer(spadeKeyBytes) || spadeKeyBytes.length < 3) return '';
  const paddingLength = (spadeKeyBytes[0] ^ spadeKeyBytes[1] ^ spadeKeyBytes[2]) - 48;
  if (spadeKeyBytes.length < paddingLength + 2) return '';
  const innerInput = spadeKeyBytes.subarray(1, spadeKeyBytes.length - paddingLength);
  const tempBuffer = decryptSpadeInner(innerInput);
  if (tempBuffer.length === 0) return '';
  const skipBytes = decodeBase36(tempBuffer[0]);
  const decodedMessageLength = spadeKeyBytes.length - paddingLength - 2;
  const endIndex = 1 + decodedMessageLength - skipBytes;
  if (endIndex > tempBuffer.length) return '';
  return tempBuffer.subarray(1, endIndex).toString('utf8');
}
function decryptSpadeA(spadeA) { try { return decryptSpade(Buffer.from(spadeA, 'base64')); } catch { return ''; } }
function hexToBuffer(hex) { if (typeof hex !== 'string' || hex.length % 2 !== 0) throw new Error('Hex length must be even.'); return Buffer.from(hex, 'hex'); }
function aesCtrDecrypt(key, iv, encrypted) { const d = crypto.createDecipheriv('aes-128-ctr', key, iv); return Buffer.concat([d.update(encrypted), d.final()]); }
function parseStsz(data) {
  const sampleSize = data.readUInt32BE(4); const count = data.readUInt32BE(8);
  if (sampleSize !== 0) return Array.from({ length: count }, () => sampleSize);
  const sizes = []; for (let i = 0; i < count; i += 1) sizes.push(data.readUInt32BE(12 + i * 4)); return sizes;
}
function parseStsc(data) {
  const entryCount = data.readUInt32BE(4); const entries = [];
  for (let i = 0; i < entryCount; i += 1) { const base = 8 + i * 12; entries.push({ firstChunk: data.readUInt32BE(base), samplesPerChunk: data.readUInt32BE(base + 4), id: data.readUInt32BE(base + 8) }); }
  return entries;
}
function parseSenc(data) {
  const count = data.readUInt32BE(4); const ivs = []; let position = 8;
  for (let i = 0; i < count; i += 1) { const iv = Buffer.alloc(16); data.copy(iv, 0, position, position + 8); ivs.push(iv); position += 8; }
  return ivs;
}
function scanForFlacMetadata(stsdData) {
  const marker = Buffer.from([0x64, 0x66, 0x4c, 0x61]);
  const index = stsdData.indexOf(marker);
  if (index === -1 || index < 4) return Buffer.alloc(0);
  const boxSize = stsdData.readUInt32BE(index - 4);
  const contentStart = index + 4;
  const contentEnd = Math.min(index - 4 + boxSize, stsdData.length);
  if (contentEnd <= contentStart) return Buffer.alloc(0);
  return stsdData.subarray(contentStart, contentEnd);
}
function replaceEncaWithMp4a(buffer, searchStart, searchEnd) {
  const target = Buffer.from('enca'); const replacement = Buffer.from('mp4a');
  for (let index = searchStart; index + 4 <= searchEnd; index += 1) { if (buffer.subarray(index, index + 4).equals(target)) { replacement.copy(buffer, index); break; } }
}

// ===================== TrackDecryptor =====================
class TrackDecryptor {
  resolveKey(spadeA) {
    if (!spadeA) throw new Error('spade_a is required.');
    const isHex = /^[0-9a-fA-F]+$/.test(spadeA);
    const keyHex = isHex ? spadeA : decryptSpadeA(spadeA);
    if (!keyHex) throw new Error('Failed to resolve key from spade_a.');
    return hexToBuffer(keyHex);
  }
  decryptSampleList({ fileBuffer, key, sampleSizes, ivs, mdatOffset }) {
    const out = []; let off = mdatOffset + 8;
    for (let i = 0; i < sampleSizes.length; i += 1) {
      const size = sampleSizes[i]; const iv = ivs[i];
      if (!iv) throw new Error('Missing IV for sample ' + i);
      out.push(aesCtrDecrypt(key, iv, fileBuffer.subarray(off, off + size)));
      off += size;
    }
    return out;
  }
  buildFlacFile(flacMetadata, decryptedSamples) {
    const body = flacMetadata.length > 4 ? flacMetadata.subarray(4) : flacMetadata;
    return Buffer.concat([Buffer.from('fLaC'), body, ...decryptedSamples]);
  }
  buildM4aFile(fileBuffer, decryptedSamples, mdat, stsd) {
    const output = Buffer.from(fileBuffer); let wp = mdat.offset + 8;
    for (const s of decryptedSamples) { s.copy(output, wp); wp += s.length; }
    replaceEncaWithMp4a(output, stsd.offset, stsd.offset + stsd.size);
    return output;
  }
  decrypt({ encryptedBuffer, spadeA }) {
    if (!Buffer.isBuffer(encryptedBuffer) || encryptedBuffer.length === 0) throw new Error('empty buffer');
    const key = this.resolveKey(spadeA);
    const moov = Mp4Box.findBox(encryptedBuffer, 'moov');
    if (moov.isEmpty()) throw new Error("'moov' not found");
    const trak = Mp4Box.findBox(encryptedBuffer, 'trak', moov.offset + 8, moov.offset + moov.size);
    const mdia = Mp4Box.findBox(encryptedBuffer, 'mdia', trak.offset + 8, trak.offset + trak.size);
    const minf = Mp4Box.findBox(encryptedBuffer, 'minf', mdia.offset + 8, mdia.offset + mdia.size);
    const stbl = Mp4Box.findBox(encryptedBuffer, 'stbl', minf.offset + 8, minf.offset + minf.size);
    const stsd = Mp4Box.findBox(encryptedBuffer, 'stsd', stbl.offset + 8, stbl.offset + stbl.size);
    const stsz = Mp4Box.findBox(encryptedBuffer, 'stsz', stbl.offset + 8, stbl.offset + stbl.size);
    const stsc = Mp4Box.findBox(encryptedBuffer, 'stsc', stbl.offset + 8, stbl.offset + stbl.size);
    const stco = Mp4Box.findBox(encryptedBuffer, 'stco', stbl.offset + 8, stbl.offset + stbl.size);
    let senc = Mp4Box.findBox(encryptedBuffer, 'senc', moov.offset + 8, moov.offset + moov.size);
    if (senc.isEmpty()) senc = Mp4Box.findBox(encryptedBuffer, 'senc', stbl.offset + 8, stbl.offset + stbl.size);
    if (senc.isEmpty()) throw new Error("'senc' not found");
    const mdat = Mp4Box.findBox(encryptedBuffer, 'mdat');
    if (mdat.isEmpty()) throw new Error("'mdat' not found");
    const flacMetadata = scanForFlacMetadata(stsd.data);
    const isFlac = flacMetadata.length > 0;
    const sampleSizes = parseStsz(stsz.data);
    const ivs = parseSenc(senc.data);
    if (sampleSizes.length !== ivs.length) throw new Error('sample/iv count mismatch ' + sampleSizes.length + '/' + ivs.length);
    const decryptedSamples = this.decryptSampleList({ fileBuffer: encryptedBuffer, key, sampleSizes, ivs, mdatOffset: mdat.offset });
    const outputBuffer = isFlac ? this.buildFlacFile(flacMetadata, decryptedSamples) : this.buildM4aFile(encryptedBuffer, decryptedSamples, mdat, stsd);
    return { buffer: outputBuffer, extension: isFlac ? '.flac' : '.m4a' };
  }
}

// ===================== http helpers =====================
function requestBuffer(url, opts, body) {
  return new Promise((resolve, reject) => {
    const u = new URL(url);
    const lib = u.protocol === 'http:' ? http : https;
    const req = lib.request(u, { method: (opts && opts.method) || 'GET', headers: (opts && opts.headers) || {} }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume();
        return requestBuffer(new URL(res.headers.location, url).toString(), opts, body).then(resolve, reject);
      }
      const chunks = [];
      res.on('data', (d) => chunks.push(d));
      res.on('end', () => resolve({ status: res.statusCode, buffer: Buffer.concat(chunks) }));
    });
    req.on('error', reject);
    req.setTimeout(30000, () => req.destroy(new Error('timeout')));
    if (body != null) req.write(body);
    req.end();
  });
}

function signHeaders(bdms, url, base) {
  const headerLines = [];
  for (const k of Object.keys(base)) headerLines.push(k + '\r\n' + base[k]);
  const sig = String(bdms.generateHttpSignatureHeaders(url, headerLines.join('\r\n'))).split('\r\n').filter((t) => t.trim());
  const headers = Object.assign({}, base);
  for (let i = 0; i < Math.floor(sig.length / 2); i++) headers[sig[i * 2]] = sig[i * 2 + 1];
  return headers;
}

// ===================== 流式输出 / 进程协议 =====================
// 结果写到 resultPath（Rust 轮询它拿明文路径）；流式写入时提前返回路径，
// 边下载边解密写盘，播放器同时读取仍在增长的文件（Rust 侧 GrowingFile）。
function writeJsonAtomic(file, obj) {
  const tmp = file + '.tmp-' + process.pid + '-' + Date.now();
  fs.writeFileSync(tmp, JSON.stringify(obj));
  try { fs.renameSync(tmp, file); } catch (e) { try { fs.unlinkSync(tmp); } catch {} throw e; }
}
function finishResult(resultPath, obj) {
  if (resultPath) writeJsonAtomic(resultPath, obj);
  else process.stdout.write(JSON.stringify(obj));
}
function safeUnlink(p) { try { fs.unlinkSync(p); } catch {} }

function requestStream(url, headers, redirects = 0) {
  return new Promise((resolve, reject) => {
    const u = new URL(url);
    const lib = u.protocol === 'http:' ? http : https;
    const req = lib.get(u, { headers: headers || {} }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume();
        if (redirects >= 5) return reject(new Error('too many redirects'));
        return requestStream(new URL(res.headers.location, url).toString(), headers, redirects + 1).then(resolve, reject);
      }
      if (res.statusCode < 200 || res.statusCode >= 300) {
        res.resume();
        return reject(new Error('media HTTP ' + res.statusCode));
      }
      resolve(res);
    });
    req.on('error', reject);
    req.setTimeout(30000, () => req.destroy(new Error('timeout')));
  });
}

// 从 moov 中取解密所需信息（与 TrackDecryptor.decrypt 同套解析，但支持只拿到文件头部）
function parseTrackBoxes(buffer, moov) {
  const trak = Mp4Box.findBox(buffer, 'trak', moov.offset + 8, moov.offset + moov.size);
  if (trak.isEmpty()) throw new Error("'trak' not found");
  const mdia = Mp4Box.findBox(buffer, 'mdia', trak.offset + 8, trak.offset + trak.size);
  if (mdia.isEmpty()) throw new Error("'mdia' not found");
  const minf = Mp4Box.findBox(buffer, 'minf', mdia.offset + 8, mdia.offset + mdia.size);
  if (minf.isEmpty()) throw new Error("'minf' not found");
  const stbl = Mp4Box.findBox(buffer, 'stbl', minf.offset + 8, minf.offset + minf.size);
  if (stbl.isEmpty()) throw new Error("'stbl' not found");
  const stsd = Mp4Box.findBox(buffer, 'stsd', stbl.offset + 8, stbl.offset + stbl.size);
  if (stsd.isEmpty()) throw new Error("'stsd' not found");
  const stsz = Mp4Box.findBox(buffer, 'stsz', stbl.offset + 8, stbl.offset + stbl.size);
  if (stsz.isEmpty()) throw new Error("'stsz' not found");
  let senc = Mp4Box.findBox(buffer, 'senc', moov.offset + 8, moov.offset + moov.size);
  if (senc.isEmpty()) senc = Mp4Box.findBox(buffer, 'senc', stbl.offset + 8, stbl.offset + stbl.size);
  if (senc.isEmpty()) throw new Error("'senc' not found");
  const flacMetadata = scanForFlacMetadata(stsd.data);
  const sampleSizes = parseStsz(stsz.data);
  const ivs = parseSenc(senc.data);
  if (sampleSizes.length !== ivs.length) throw new Error('sample/iv count mismatch ' + sampleSizes.length + '/' + ivs.length);
  return { stsd, isFlac: flacMetadata.length > 0, flacMetadata, sampleSizes, ivs };
}

// 扫描已下载的文件头部：返回 { ready: { moov, mdatOffset } } | { fallback: true } | null（还需更多数据）
// moov 在 mdat 之前的常见布局才能边下边解；mp4 的 moov 在尾部则退回整首缓冲方案。
function tryParseHead(buf) {
  let pos = 0;
  let moov = null;
  while (pos + 8 <= buf.length) {
    const size = buf.readUInt32BE(pos);
    const type = buf.subarray(pos + 4, pos + 8).toString('ascii');
    if (size === 1) return { fallback: true }; // largesize 不常见，交给完整缓冲
    if (size === 0 && type === 'mdat') {
      if (!moov) return { fallback: true };
      return { ready: { moov, mdatOffset: pos } };
    }
    if (size < 8) return { fallback: true };
    if (type === 'mdat') {
      if (!moov) return { fallback: true };
      return { ready: { moov, mdatOffset: pos } };
    }
    if (type === 'moov') {
      if (pos + size > buf.length) return null;
      moov = Mp4Box.fromBuffer(buf, pos);
    }
    pos += size;
  }
  return null;
}

// 整首下载后的完整解密（缓存未命中但流式不可用、或未加密流时使用）
function decryptWholeToFile(encryptedBuffer, spadeA, enc, outDir, prefix, level, duration, resultPath) {
  let outBuf = encryptedBuffer;
  let ext = '.m4a';
  if (enc.encrypt && spadeA) {
    const dec = new TrackDecryptor().decrypt({ encryptedBuffer, spadeA });
    outBuf = dec.buffer; ext = dec.extension;
  }
  const outPath = path.join(outDir, prefix + ext);
  fs.writeFileSync(outPath, outBuf);
  finishResult(resultPath, { ok: true, path: outPath, extension: ext, level, duration });
}

// 流式下载 + 边下边解密：解析头部 → 写出明文头 + meta → 逐样本解密追加
function streamOrFullDecrypt({ url, spadeA, enc, level, duration, prefix, outDir, resultPath }) {
  const needDecrypt = Boolean(enc.encrypt && spadeA);
  if (!needDecrypt) {
    // 明文流：整首下载后落盘（极少见）
    return requestBuffer(url, { headers: { 'User-Agent': 'Mozilla/5.0' } }).then((dl) => {
      if (dl.status < 200 || dl.status >= 300) throw new Error('media HTTP ' + dl.status);
      decryptWholeToFile(dl.buffer, spadeA, enc, outDir, prefix, level, duration, resultPath);
    });
  }
  return new Promise((resolve, reject) => {
    let mode = 'head';
    let headBuf = Buffer.alloc(0);
    let fullChunks = [];
    let settled = false;
    let fd = 0;
    let markerPath = '';
    let metaPath = '';
    let errMarker = '';
    let finalPath = '';
    let streamingStarted = false;

    const fail = (e) => {
      if (settled) return;
      settled = true;
      const msg = String((e && e.message) || e);
      if (streamingStarted) {
        try { if (fd) fs.closeSync(fd); } catch {}
        fd = 0;
        // 保留 .part 标记：残缺文件不能被当作缓存命中；err 标记让播放器立即结束等待
        try { fs.writeFileSync(errMarker, msg); } catch {}
      } else if (resultPath) {
        try { writeJsonAtomic(resultPath, { ok: false, error: msg }); } catch {}
      } else {
        process.stdout.write(JSON.stringify({ ok: false, error: msg }));
      }
      reject(e);
    };

    const flushOut = (st) => {
      if (!st.outParts.length) return;
      const b = st.outParts.length === 1 ? st.outParts[0] : Buffer.concat(st.outParts, st.outLen);
      fs.writeSync(fd, b);
      st.outParts = []; st.outLen = 0;
    };

    const consume = (st, chunk) => {
      if (!chunk || !chunk.length) return;
      let pending = st.encPending.length ? Buffer.concat([st.encPending, chunk]) : chunk;
      let off = 0;
      while (st.sampleIdx < st.sampleSizes.length) {
        const size = st.sampleSizes[st.sampleIdx];
        if (off + size > pending.length) break;
        const iv = st.ivs[st.sampleIdx];
        const plain = aesCtrDecrypt(st.key, iv, pending.subarray(off, off + size));
        st.outParts.push(plain); st.outLen += plain.length;
        off += size; st.sampleIdx += 1;
        if (st.outLen >= 32 * 1024) flushOut(st);
      }
      if (off > 0) st.encPending = Buffer.from(pending.subarray(off));
      else st.encPending = pending;
    };

    const startStreaming = (head, st) => {
      const moov = st.moov;
      const boxes = parseTrackBoxes(head, moov);
      const decryptor = new TrackDecryptor();
      const key = decryptor.resolveKey(spadeA);
      const totalSamples = boxes.sampleSizes.reduce((a, c) => a + c, 0);
      let headerBuf;
      let ext;
      if (boxes.isFlac) {
        const body = boxes.flacMetadata.length > 4 ? boxes.flacMetadata.subarray(4) : boxes.flacMetadata;
        headerBuf = Buffer.concat([Buffer.from('fLaC'), body]);
        ext = '.flac';
      } else {
        headerBuf = Buffer.from(head.subarray(0, st.mdatOffset + 8));
        replaceEncaWithMp4a(headerBuf, boxes.stsd.offset, boxes.stsd.offset + boxes.stsd.size);
        ext = '.m4a';
      }
      const totalOut = headerBuf.length + totalSamples;
      finalPath = path.join(outDir, prefix + ext);
      markerPath = finalPath + '.part';
      metaPath = finalPath + '.meta';
      errMarker = metaPath + '.err';
      safeUnlink(errMarker);
      fs.writeFileSync(markerPath, '');
      fd = fs.openSync(finalPath, 'w');
      fs.writeSync(fd, headerBuf);
      // meta 给 Rust GrowingFile 提供文件总长度；先 meta 再 result，保证播放器打开时 meta 已存在
      fs.writeFileSync(metaPath, JSON.stringify({ total: totalOut, level, duration }));
      streamingStarted = true;
      finishResult(resultPath, { ok: true, path: finalPath, extension: ext, level, duration, total: totalOut, streaming: true });
      const st2 = {
        key,
        sampleSizes: boxes.sampleSizes,
        ivs: boxes.ivs,
        sampleIdx: 0,
        encPending: Buffer.alloc(0),
        outParts: [],
        outLen: 0,
      };
      const leftover = head.subarray(st.mdatOffset + 8);
      if (leftover.length) consume(st2, Buffer.from(leftover));
      return st2;
    };

    let streamState = null;

    requestStream(url, { 'User-Agent': 'Mozilla/5.0' }).then((res) => {
      res.on('data', (chunk) => {
        try {
          if (settled) return;
          if (mode === 'head') {
            headBuf = headBuf.length ? Buffer.concat([headBuf, chunk]) : chunk;
            const p = tryParseHead(headBuf);
            if (p && p.fallback) {
              mode = 'buffer';
              fullChunks = [headBuf];
              headBuf = Buffer.alloc(0);
              return;
            }
            if (p && p.ready) {
              mode = 'streaming';
              streamState = startStreaming(headBuf, p.ready);
              headBuf = Buffer.alloc(0);
              return;
            }
            if (headBuf.length > 4 * 1024 * 1024) {
              mode = 'buffer';
              fullChunks = [headBuf];
              headBuf = Buffer.alloc(0);
            }
          } else if (mode === 'buffer') {
            fullChunks.push(chunk);
          } else if (mode === 'streaming') {
            consume(streamState, chunk);
          }
        } catch (e) {
          fail(e);
          try { res.destroy(); } catch {}
        }
      });
      res.on('end', () => {
        try {
          if (settled) return;
          if (mode === 'streaming') {
            flushOut(streamState);
            if (streamState.sampleIdx !== streamState.sampleSizes.length) {
              throw new Error('sample count mismatch ' + streamState.sampleIdx + '/' + streamState.sampleSizes.length);
            }
            fs.closeSync(fd); fd = 0;
            safeUnlink(markerPath);
            safeUnlink(metaPath);
            settled = true;
            resolve();
          } else {
            const full = mode === 'buffer' ? Buffer.concat(fullChunks) : headBuf;
            decryptWholeToFile(full, spadeA, enc, outDir, prefix, level, duration, resultPath);
            settled = true;
            resolve();
          }
        } catch (e) {
          fail(e);
        }
      });
      res.on('error', fail);
    }).catch(fail);
  });
}

async function main() {
  const payloadPath = process.argv[2];
  const payload = JSON.parse(fs.readFileSync(payloadPath, 'utf8'));
  try { fs.unlinkSync(payloadPath); } catch {}
  const resultPath = payload.resultPath || '';
  try {
    let chosenUrl = '';
    let spadeA = '';
    let enc = {};
    let level = 'unknown';
    let duration = 0;
    let prefixId = '';
    if (payload.directUrl) {
      // Rust 已通过常驻签名进程取好 track_v2 并选好音质：不再 require bdms（省 ~500ms 冷启动）
      chosenUrl = String(payload.directUrl);
      enc = { encrypt: Boolean(payload.encrypt) };
      spadeA = payload.spadeA || '';
      level = payload.level || 'unknown';
      duration = payload.duration || 0;
      prefixId = String(payload.trackId || '');
    } else {
      // 兼容旧载荷：自己签名请求 track_v2
      const bdms = require(payload.bdmsPath);
      bdms.init({ deviceId: String(payload.deviceId || '') });
      const headers = signHeaders(bdms, payload.url, payload.headers);
      const body = payload.body == null ? null : String(payload.body);
      const resp = await requestBuffer(payload.url, { method: payload.method || 'POST', headers }, body);
      if (resp.status < 200 || resp.status >= 300) throw new Error('track_v2 HTTP ' + resp.status);
      const trackJson = JSON.parse(resp.buffer.toString('utf8'));
      let vm = trackJson.track_player && trackJson.track_player.video_model;
      if (typeof vm === 'string') vm = JSON.parse(vm);
      const list = (vm && vm.video_list) || [];
      if (!list.length) throw new Error('no video_list');
      const pick = (q) => list.find((v) => v.video_meta && v.video_meta.quality === q);
      const want = String(payload.quality || '').toLowerCase();
      const chosen = ((want.indexOf('lossless') >= 0 || want.indexOf('jymaster') >= 0) ? pick('lossless')
        : want.indexOf('hires') >= 0 ? pick('hi_res')
          : (want.indexOf('higher') >= 0 || want.indexOf('exhigh') >= 0) ? pick('higher') : null)
        || pick('lossless') || pick('hi_res') || pick('highest') || pick('higher') || pick('medium') || list[0];
      if (!chosen || !chosen.main_url) throw new Error('no stream url');
      enc = chosen.encrypt_info || {};
      spadeA = enc.spade_a || chosen.play_auth || '';
      const track = trackJson.track || {};
      level = (chosen.video_meta && chosen.video_meta.quality) || 'unknown';
      duration = track.duration || track.duration_ms || 0;
      prefixId = String(track.id || '');
      chosenUrl = chosen.main_url;
    }
    const fileLevel = payload.fileLevel || level;
    const minSize = Math.max(1024, Number(payload.minSize) || 0);
    const prefix = 'qishui-' + prefixId + '-' + fileLevel;
    // 清掉上次被取消/中断留下的残缺文件（带 .part 标记的）
    try {
      for (const f of fs.readdirSync(payload.outDir)) {
        if (f.startsWith(prefix + '.') && f.endsWith('.part')) {
          safeUnlink(path.join(payload.outDir, f.slice(0, -5)));
          safeUnlink(path.join(payload.outDir, f));
        }
      }
    } catch {}
    // 缓存命中兜底：同一首同一音质之前已完整解密过，直接复用明文文件
    if (prefixId) {
      let hit = '';
      try {
        hit = fs.readdirSync(payload.outDir).find((f) => {
          if (!f.startsWith(prefix + '.') || !/\.(m4a|flac)$/.test(f)) return false;
          if (fs.existsSync(path.join(payload.outDir, f + '.part'))) return false;
          try { return fs.statSync(path.join(payload.outDir, f)).size >= minSize; } catch { return false; }
        }) || '';
      } catch {}
      if (hit) {
        finishResult(resultPath, {
          ok: true,
          path: path.join(payload.outDir, hit),
          extension: path.extname(hit),
          level,
          duration,
          cached: true,
        });
        return;
      }
    }
    await streamOrFullDecrypt({
      url: chosenUrl,
      spadeA,
      enc,
      level,
      duration,
      prefix,
      outDir: payload.outDir,
      resultPath,
    });
  } catch (e) {
    const msg = String((e && e.message) || e);
    if (!resultPath || !fs.existsSync(resultPath)) {
      if (resultPath) writeJsonAtomic(resultPath, { ok: false, error: msg });
      else process.stdout.write(JSON.stringify({ ok: false, error: msg }));
    }
  }
}

main();
