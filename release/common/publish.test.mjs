import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { releaseAssets, releasePlatforms } from "./collect-assets.mjs";
import { assembleRelease, channelUploads, existingDraft, formatChecksums, publishUpdateChannel, releaseFiles } from "./publish.mjs";
import { serverAsset, serverSystems } from "./servers.mjs";

test("缺少任一平台、远程服务器或出现额外文件时拒绝发布", async (t) => {
  const directory = mkdtempSync(join(tmpdir(), "ik-publish-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const version = "0.01";
  const options = { version, tag: `v${version}`, directory };
  const files = [...releasePlatforms.flatMap((platform) => releaseAssets(platform, version).map((asset) => asset.name)),
    ...serverSystems.map((system) => serverAsset(version, system))];
  assert.throws(() => releaseFiles(options), /missing or empty/);
  for (const name of files) writeFileSync(join(directory, name), name);
  assert.deepEqual(releaseFiles(options), files.sort());
  assert.throws(() => releaseFiles({ ...options, tag: "v0.02" }), /does not match/);
  writeFileSync(join(directory, "unexpected"), "x");
  assert.throws(() => releaseFiles(options), /unexpected/);
  rmSync(join(directory, "unexpected"));
  await assembleRelease(options);
  const checksums = readFileSync(join(directory, "SHA256SUMS"), "utf8");
  assert.equal(checksums.split("\n").filter(Boolean).length, files.length);
  for (const name of files) assert.ok(checksums.includes(`${createHash("sha256").update(name).digest("hex")}  ${name}\n`));
});

test("保留不可变正式版本，只允许重试唯一草稿", () => {
  const draft = { tag_name: "v0.01", draft: true };
  assert.equal(existingDraft([draft], "v0.01"), draft);
  assert.throws(() => existingDraft([draft, draft], "v0.01"), /multiple/);
  assert.throws(() => existingDraft([{ ...draft, draft: false }], "v0.01"), /already published/);
  assert.throws(() => formatChecksums([{ name: "bad\nname", sha256: "a".repeat(64) }]), /unsupported/);
});

test("更新通道先部署包，最后更新清单，不删除旧服务器", (t) => {
  const previous = process.env.IK_IDE_UPDATE_BASE_URL;
  process.env.IK_IDE_UPDATE_BASE_URL = "https://github.com/owner/ik-ide/releases";
  t.after(() => {
    if (previous === undefined) delete process.env.IK_IDE_UPDATE_BASE_URL;
    else process.env.IK_IDE_UPDATE_BASE_URL = previous;
  });
  const files = ["appcast-windows.xml", "ik-ide-0.01-windows-x64-setup.exe", "ik-ide-server-0.01-Linux-x86_64", "SHA256SUMS"];
  assert.deepEqual(channelUploads(files), { payloads: files.slice(1, 3), feeds: [files[0]] });
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    return args[0] === "api" ? JSON.stringify([[{ tag_name: "updates-stable", html_url: "channel" }]]) : "";
  };
  publishUpdateChannel({ gh, repository: "owner/ik-ide", version: "0.01", sha: "a".repeat(40), directory: "assets", files });
  assert.equal(calls.length, 3);
  assert.ok(calls[1].includes(join("assets", files[1])));
  assert.ok(!calls[1].includes(join("assets", files[0])));
  assert.ok(calls[2].includes(join("assets", files[0])));
  assert.ok(calls.every((args) => !args.includes("delete")));
});
