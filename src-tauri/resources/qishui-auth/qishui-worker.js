'use strict';
// 汽水音乐常驻签名进程（由 Rust 端按需启动并复用）。
// bdms.node 的加载初始化约 500ms，之前每次签名/每次取歌都要新起一次 Node 付这笔冷启动；
// 改成常驻进程后只在首次使用时付一次。协议：stdin 每行一个 JSON 任务 {id, ...}，
// stdout 每行一个 JSON 结果 {id, status, body|error}。
const https = require('https');
const http = require('http');
const readline = require('readline');

let bdms = null;
let bdmsError = '';
try {
  bdms = require(process.argv[2]);
} catch (e) {
  bdmsError = String((e && e.message) || e);
}

function signHeaders(url, base) {
  const lines = [];
  for (const k of Object.keys(base)) lines.push(k + '\r\n' + base[k]);
  const sig = String(bdms.generateHttpSignatureHeaders(url, lines.join('\r\n')))
    .split('\r\n')
    .filter((t) => t.trim());
  const headers = Object.assign({}, base);
  for (let i = 0; i < Math.floor(sig.length / 2); i++) headers[sig[i * 2]] = sig[i * 2 + 1];
  return headers;
}

function sendHttp(job) {
  return new Promise((resolve) => {
    try {
      const u = new URL(job.url);
      const lib = u.protocol === 'http:' ? http : https;
      const body = job.body == null ? null : String(job.body);
      const req = lib.request(u, { method: job.method || 'GET', headers: job.headers || {} }, (res) => {
        const chunks = [];
        res.on('data', (d) => chunks.push(d));
        res.on('end', () =>
          resolve({ status: res.statusCode, body: Buffer.concat(chunks).toString('utf8') })
        );
      });
      req.on('error', (e) => resolve({ status: 0, error: String((e && e.message) || e) }));
      req.setTimeout(30000, () => req.destroy(new Error('timeout')));
      if (body != null) req.write(body);
      req.end();
    } catch (e) {
      resolve({ status: 0, error: String((e && e.message) || e) });
    }
  });
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
  let job;
  try {
    job = JSON.parse(line);
  } catch {
    return;
  }
  const id = job.id;
  try {
    if (!bdms) throw new Error('bdms 加载失败: ' + bdmsError);
    if (typeof bdms.init === 'function') bdms.init({ deviceId: String(job.deviceId || '') });
    const headers = signHeaders(job.url, job.headers || {});
    sendHttp({ url: job.url, method: job.method, headers, body: job.body }).then((res) => {
      res.id = id;
      process.stdout.write(JSON.stringify(res) + '\n');
    });
  } catch (e) {
    process.stdout.write(
      JSON.stringify({ id, status: 0, error: String((e && e.message) || e) }) + '\n'
    );
  }
});
rl.on('close', () => process.exit(0));
