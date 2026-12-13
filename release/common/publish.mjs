// 汇总全部已验证产物和 SHA256SUMS，先上传草稿，完整后自动公开发布。
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, createReadStream, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import { releaseAssets, releasePlatforms, requireFile } from "./collect-assets.mjs";
import { serverAsset, serverSystems } from "./servers.mjs";
import { channelBase, channelOf } from "./config.mjs";
import { currentNotes, workspaceVersion } from "./version.mjs";

// SHA256SUMS uses the GNU coreutils format (`sha256sum -c SHA256SUMS`; on Windows compare with
// `Get-FileHash <file> -Algorithm SHA256`).
const CHECKSUMS_FILE = "SHA256SUMS";

function hashFile(path) {
  return new Promise((resolve, reject) => {
    const hash = createHash("sha256");
    createReadStream(path)
      .on("error", reject)
      .on("data", (chunk) => hash.update(chunk))
      .on("end", () => resolve(hash.digest("hex")));
  });
}

/** `<hex>  <name>` lines sorted by name; the checksums file never lists itself. */
export function formatChecksums(entries) {
  const lines = entries
    .filter(({ name }) => name !== CHECKSUMS_FILE)
    .map(({ name, sha256 }) => {
      if (!/^[0-9a-f]{64}$/.test(sha256)) {
        throw new Error(`${name}: not a SHA-256 digest`);
      }
      if (/[\r\n\\]/.test(name)) {
        throw new Error(`${name}: unsupported character in asset name`);
      }
      return { name, line: `${sha256}  ${name}` };
    })
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  return lines.map(({ line }) => `${line}\n`).join("");
}

// Every platform's files and every remote server must be present, and nothing else.
export function releaseFiles({ version, tag, directory }) {
  if (tag !== `v${version}`) throw new Error(`Tag ${tag} does not match the VERSION file ${version}`);
  const files = [
    ...releasePlatforms.flatMap((platform) =>
      releaseAssets(platform, version).map((spec) => spec.name)),
    ...serverSystems.map((system) => serverAsset(version, system)),
  ];
  for (const name of files) requireFile(join(directory, name));
  const allowed = new Set([...files, CHECKSUMS_FILE]);
  for (const name of readdirSync(directory)) {
    if (!allowed.has(name)) throw new Error(`unexpected release asset: ${name}`);
  }
  return files.sort();
}

export async function assembleRelease(options) {
  const files = releaseFiles(options);
  const entries = await Promise.all(files.map(async (name) => ({ name, sha256: await hashFile(join(options.directory, name)) })));
  writeFileSync(join(options.directory, CHECKSUMS_FILE), formatChecksums(entries));
  return [...files, CHECKSUMS_FILE];
}

export function existingDraft(releases, tag) {
  const matches = releases.filter((release) => release.tag_name === tag);
  if (matches.length > 1) throw new Error(`${tag} has multiple releases; remove the duplicate drafts before retrying`);
  if (matches[0] && !matches[0].draft) throw new Error(`${tag} is already published; refusing to replace its assets`);
  return matches[0];
}

function releaseNotes(version) {
  const stem = `ik-ide-${version}`;
  const archX64 = releaseAssets("linux-x64", version).find((asset) => asset.directory === "arch");
  const archArm64 = releaseAssets("linux-arm64", version).find((asset) => asset.directory === "arch");
  const notes = ["zh-cn", "en"].map((locale) => currentNotes(locale, version)).join("\n\n");
  return `${notes}

### Downloads

| Platform | Download |
| --- | --- |
| macOS · Apple silicon | \`${stem}-macos-arm64.dmg\` |
| macOS · Intel | \`${stem}-macos-x64.dmg\` |
| Linux · x86_64 | \`${stem}-linux-x64.AppImage\`, \`.deb\` or \`.rpm\` |
| Linux · ARM64 | \`${stem}-linux-arm64.AppImage\`, \`.deb\` or \`.rpm\` |
${archX64 ? `| Arch Linux · x86_64 | \`${archX64.name}\` |\n` : ""}${archArm64 ? `| Arch Linux ARM · ARM64 | \`${archArm64.name}\` |\n` : ""}| Windows · x86_64 | \`${stem}-windows-x64-setup.exe\` |
| Windows · x86_64 · MSI | \`${stem}-windows-x64.msi\` |
| Windows · x86_64 · Portable | \`${stem}-windows-x64-portable.zip\` |
| Windows · ARM64 | \`${stem}-windows-arm64-setup.exe\` |
| Windows · ARM64 · MSI | \`${stem}-windows-arm64.msi\` |
| Windows · ARM64 · Portable | \`${stem}-windows-arm64-portable.zip\` |

Checksums are in \`SHA256SUMS\`. The signed \`appcast-*.xml\` files are the in-app update feeds deployed to the configured update host, and the \`ik-ide-server-*\` files are the remote servers ik-ide downloads from there for SSH hosts.
`;
}

export function channelUploads(files) {
  return {
    payloads: files.filter((name) => !name.startsWith("appcast-") && name !== CHECKSUMS_FILE),
    feeds: files.filter((name) => name.startsWith("appcast-")),
  };
}

export function publishUpdateChannel({ gh, repository, version, sha, directory, files }) {
  const channel = channelOf(version);
  const tag = `updates-${channel}`;
  const expected = `https://github.com/${repository}/releases/download/${tag}`;
  if (channelBase(version) !== expected) throw new Error("自动部署要求更新地址指向本仓库的 Releases");
  const releases = JSON.parse(gh(["api", `repos/${repository}/releases?per_page=100`, "--paginate", "--slurp"])).flat();
  let release = releases.find((item) => item.tag_name === tag);
  if (!release) {
    // 先建 ref，避免创建含工作流的 tag 时使用 target_commitish 的权限问题。
    const refs = JSON.parse(gh(["api", `repos/${repository}/git/matching-refs/tags/${tag}`]));
    if (!refs.some((ref) => ref.ref === `refs/tags/${tag}`)) {
      gh(["api", "--method", "POST", `repos/${repository}/git/refs`, "--input", "-"], JSON.stringify({ ref: `refs/tags/${tag}`, sha }));
    }
    release = JSON.parse(gh(["api", "--method", "POST", `repos/${repository}/releases`, "--input", "-"], JSON.stringify({
      tag_name: tag, name: channel === "stable" ? "稳定版更新通道" : "测试版更新通道",
      draft: false, prerelease: true, make_latest: "false",
      body: "供应用自动更新使用。安装包请从带版本号的正式发行版下载。",
    })));
  }
  const { payloads, feeds } = channelUploads(files);
  // 保留旧版远程服务器；先上传全部安装包，最后才切换签名更新清单。
  gh(["release", "upload", tag, ...payloads.map((name) => join(directory, name)), "--repo", repository, "--clobber"]);
  gh(["release", "upload", tag, ...feeds.map((name) => join(directory, name)), join(directory, CHECKSUMS_FILE), "--repo", repository, "--clobber"]);
  console.log(`更新通道已部署：${release.html_url}`);
}

async function main() {
  const args = process.argv.slice(2);
  const value = (flag) => args[args.indexOf(flag) + 1];
  for (const flag of ["--tag", "--sha", "--dir"]) {
    if (!args.includes(flag) || !value(flag)) throw new Error(`missing ${flag}`);
  }
  const tag = value("--tag");
  const sha = value("--sha");
  if (!/^[0-9a-f]{40}$/.test(sha)) throw new Error("--sha must be an immutable Git commit");
  const repository = process.env.GH_REPO;
  const directory = value("--dir");
  const version = workspaceVersion(process.cwd());
  if (args.includes("--publish") && channelBase(version) !== `https://github.com/${repository}/releases/download/updates-${channelOf(version)}`) {
    throw new Error("自动发布前必须将 IK_IDE_UPDATE_BASE_URL 设置为本仓库的 https://github.com/<owner>/<repo>/releases");
  }
  const files = await assembleRelease({ version, tag, directory });
  // A dry run exercises manifest/checksum generation without a GitHub write.
  if (args.includes("--dry-run")) {
    console.log(files.join("\n"));
    return;
  }
  const gh = (args, input) => execFileSync("gh", args, { encoding: "utf8", input, maxBuffer: 16 * 1024 * 1024 });
  // Resolve the actual tag, including annotated tags, never a same-named branch.
  const commit = JSON.parse(gh(["api", `repos/${repository}/commits/${encodeURIComponent(`refs/tags/${tag}`)}`]));
  if (commit.sha !== sha) throw new Error(`${tag} moved since the build started (${sha} -> ${commit.sha})`);
  const pages = JSON.parse(gh(["api", `repos/${repository}/releases?per_page=100`, "--paginate", "--slurp"]));
  let release = existingDraft(pages.flat(), tag);
  const unexpected = (release?.assets ?? []).filter(({ name }) => !files.includes(name));
  if (unexpected.length) {
    throw new Error(`draft contains assets outside this build; remove or reconcile them before retrying: ${unexpected.map(({ name }) => name).join(", ")}`);
  }
  if (!release) {
    // The tag already exists and was verified above. An explicit target_commitish
    // can require workflow-write permission, which GITHUB_TOKEN cannot grant.
    release = JSON.parse(gh(["api", "--method", "POST", `repos/${repository}/releases`, "--input", "-"], JSON.stringify({
      tag_name: tag, name: `ik-ide ${version}`, draft: true,
      prerelease: channelOf(version) === "beta", body: releaseNotes(version),
    })));
  }
  gh(["release", "upload", tag, ...files.map((name) => join(directory, name)), "--repo", repository, "--clobber"]);
  if (args.includes("--publish")) {
    publishUpdateChannel({ gh, repository, version, sha, directory, files });
    gh(["api", "--method", "PATCH", `repos/${repository}/releases/${release.id}`, "--input", "-"], JSON.stringify({
      draft: false, make_latest: channelOf(version) === "stable" ? "true" : "false",
    }));
  }
  const state = args.includes("--publish") ? "已发布" : "草稿就绪";
  console.log(`${state}：${release.html_url}`);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${state}：${release.html_url}\n\n源提交 ${sha}；已上传 ${files.length} 个文件。\n`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
