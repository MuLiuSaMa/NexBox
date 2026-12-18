#!/usr/bin/env node
/**
 * 清理编译缓存与打包临时文件。
 *
 * 默认只删除 debug profile 和 MSIX staging，不碰 release 缓存：
 *   npm run clean:debug
 *
 * 删除全部 target、安装包生成物与临时 staging：
 *   npm run clean:all
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const cleanAll = process.argv.includes("--all");
const dryRun = process.argv.includes("--dry-run");

function isInsideRoot(target) {
  const resolved = path.resolve(target);
  return resolved === root || resolved.startsWith(`${root}${path.sep}`);
}

function formatBytes(bytes) {
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${Math.round(bytes / 1024)} KB`;
}

function getSize(target) {
  try {
    const stat = fs.lstatSync(target);
    if (stat.isFile() || stat.isSymbolicLink()) return stat.size;
    if (!stat.isDirectory()) return 0;
    return fs
      .readdirSync(target)
      .reduce((total, entry) => total + getSize(path.join(target, entry)), 0);
  } catch {
    return 0;
  }
}

function remove(target) {
  if (!isInsideRoot(target)) {
    throw new Error(`拒绝删除工作区外路径: ${target}`);
  }
  if (!fs.existsSync(target)) return 0;
  const size = getSize(target);
  if (!dryRun) {
    fs.rmSync(target, { recursive: true, force: true });
  }
  return size;
}

const debugTargets = [
  "src-tauri/target/debug",
  "installer/src-tauri/target/debug",
  "uninstaller/src-tauri/target/debug",
  "msix/staging",
  "msix/staging_full",
];

const allTargets = [
  "src-tauri/target",
  "installer/src-tauri/target",
  "uninstaller/src-tauri/target",
  "msix/staging",
  "msix/staging_full",
  "installer/src-tauri/payload.zip",
];

const targets = [
  ...(cleanAll ? allTargets : debugTargets).map((relative) => path.join(root, relative)),
];

if (cleanAll) {
  for (const dir of ["msix", "installer"]) {
    const dirPath = path.join(root, dir);
    if (!fs.existsSync(dirPath)) continue;
    for (const entry of fs.readdirSync(dirPath)) {
      if (dir === "msix" && /^NexBox_.+\.msix$/i.test(entry)) {
        targets.push(path.join(dirPath, entry));
      }
      if (dir === "installer" && /^NexBox_.+_Windows_x86_64\.exe$/i.test(entry)) {
        targets.push(path.join(dirPath, entry));
      }
    }
  }
}

let freed = 0;
for (const target of targets) {
  const size = remove(target);
  if (size === 0) continue;
  freed += size;
  console.log(`${dryRun ? "[dry-run] " : ""}${path.relative(root, target)}  ${formatBytes(size)}`);
}

console.log(`\n${dryRun ? "预计释放" : "已释放"} ${formatBytes(freed)}`);
if (!cleanAll && !dryRun) {
  console.log("release 缓存已保留；如需全部清理，运行 npm run clean:all。");
}
