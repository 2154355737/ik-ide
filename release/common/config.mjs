// Release build inputs: update channel and public key, signing thumbprint, and MSI version.
import { appendFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { publicKey, signingKey } from "./update-signing.mjs";
import { versionParts, workspaceVersion } from "./version.mjs";

export const version = () => workspaceVersion();

export function msiVersion(version) {
  const { numeric, prerelease } = versionParts(version);
  const [major, minor, patch] = numeric.split(".").map(Number);
  if (major > 255 || minor > 255 || patch > 65535) throw new Error(`${version} exceeds the MSI limits (255.255.65535)`);
  if (!prerelease) return numeric;
  const numbers = prerelease.slice(1).split(".").filter((part) => /^\d+$/.test(part));
  const revision = numbers.length ? Number(numbers.at(-1)) : 0;
  if (revision > 65535) throw new Error(`${version}: prerelease number exceeds 65535`);
  return `${numeric}.${revision}`;
}

// 更新由独立仓库的 Releases 或自己的 HTTPS 主机提供，禁止回退到原项目。
export const channelOf = (version) => versionParts(version).prerelease ? "beta" : "stable";
export function channelBase(version) {
  const value = process.env.IK_IDE_UPDATE_BASE_URL;
  if (!value || !/^https:\/\/[A-Za-z0-9.-]+(?::[0-9]+)?(?:\/[A-Za-z0-9._~/-]*)?$/.test(value)) {
    throw new Error("IK_IDE_UPDATE_BASE_URL must be the independent project's HTTPS update URL");
  }
  const url = new URL(value);
  const host = url.hostname.replace(/\.$/, "");
  if (/(?:^|\.)winc\.si$/i.test(host)
      || (["github.com", "raw.githubusercontent.com"].includes(host) && /^\/deeix-ai\/winc(?:\/|$)/i.test(url.pathname))) {
    throw new Error("IK_IDE_UPDATE_BASE_URL must not point to the original project");
  }
  const base = url.href.replace(/\/+$/, "");
  if (host === "github.com" && /^\/[^/]+\/[^/]+\/releases\/?$/.test(url.pathname)) {
    return `${base}/download/updates-${channelOf(version)}`;
  }
  return channelOf(version) === "beta" ? `${base}/beta` : base;
}

function releaseConfig({ version, thumbprint, key }) {
  if (thumbprint && !/^[0-9A-Fa-f]{40}$/.test(thumbprint)) throw new Error("--thumbprint must be a 40-digit SHA-1 certificate thumbprint");
  return {
    version, channel: channelOf(version), productName: "ik-ide", identifier: "com.ki.ik-ide",
    msiVersion: msiVersion(version), certificateThumbprint: thumbprint?.toUpperCase() ?? "",
    updateChannels: `${channelOf(version)}=${channelBase(version)}`, updatePublicKey: publicKey(key),
  };
}

function main() {
  const args = process.argv.slice(2);
  const value = (flag) => args.includes(flag) ? args[args.indexOf(flag) + 1] : undefined;
  const config = releaseConfig({ version: version(), thumbprint: value("--thumbprint"), key: signingKey() });
  if (value("--output")) writeFileSync(value("--output"), `${JSON.stringify(config)}\n`);
  else process.stdout.write(`${JSON.stringify(config)}\n`);
  if (process.env.GITHUB_ENV) {
    appendFileSync(process.env.GITHUB_ENV,
      `IK_IDE_UPDATE_CHANNELS=${config.updateChannels}\nIK_IDE_UPDATE_PUBLIC_KEY=${config.updatePublicKey}\n`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
