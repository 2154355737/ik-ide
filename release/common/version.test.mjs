import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import test from "node:test";
import { releaseAssets, releasePlatforms } from "./collect-assets.mjs";
import { channelBase, channelOf, msiVersion } from "./config.mjs";
import { currentReleaseSource } from "./source.mjs";
import { currentNotes, root, versionParts, workspaceVersion } from "./version.mjs";

test("the two-part public version has a native version without changing asset names", () => {
  assert.deepEqual(versionParts("0.01"), {
    numeric: "0.1.0", prerelease: "", semver: "0.1.0",
  });
  assert.equal(msiVersion("0.01"), "0.1.0");
  assert.equal(channelOf("0.01"), "stable");
  for (const platform of releasePlatforms) {
    for (const asset of releaseAssets(platform, "0.01").filter((asset) => !asset.feed)) {
      assert.match(asset.name, /^ik-ide-0\.01-/);
    }
  }
  assert.ok(releaseAssets("linux-x64", "0.01").some((asset) => asset.directory === "arch"));
});

test("normal release and prerelease versions still work", () => {
  assert.equal(versionParts("1.2.3-beta.4+test").semver, "1.2.3-beta.4+test");
  assert.equal(msiVersion("1.2.3-beta.4"), "1.2.3.4");
  assert.equal(channelOf("1.2.3-beta.4"), "beta");
  assert.equal(channelOf("1.2.3+build-with-hyphens"), "stable");
  assert.throws(() => msiVersion("1.256.0"), /MSI limits/);
  assert.throws(() => versionParts("0.01.2.3"), /Invalid release version/);
});

test("both bundled changelogs start at the exact public label", () => {
  const version = workspaceVersion();
  for (const locale of ["zh-cn", "en"]) {
    assert.ok(currentNotes(locale, version).startsWith(`## ${version} · `));
    assert.throws(() => currentNotes(locale, "99.99"), /must start/);
  }
});

test("release source must match the checked-out commit and tag", () => {
  const sha = execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
  const tag = `v${workspaceVersion()}`;
  const env = { GITHUB_SHA: sha, GITHUB_REF: `refs/tags/${tag}` };
  assert.deepEqual(currentReleaseSource(env), { sha, releaseTag: tag });
  assert.throws(() => currentReleaseSource({ ...env, RELEASE_TAG: "v99.99" }), /does not match/);
  assert.throws(() => currentReleaseSource({ ...env, GITHUB_SHA: "a".repeat(40) }), /checkout does not match/);
});

test("update channels need their own HTTPS host or repository", (t) => {
  const previous = process.env.IK_IDE_UPDATE_BASE_URL;
  t.after(() => {
    if (previous === undefined) delete process.env.IK_IDE_UPDATE_BASE_URL;
    else process.env.IK_IDE_UPDATE_BASE_URL = previous;
  });
  for (const value of ["", "http://updates.example.org", "https://dl.winc.si/updates",
    "https://winc.si./", "https://github.com/DEEIX-AI/Winc/releases"]) {
    process.env.IK_IDE_UPDATE_BASE_URL = value;
    assert.throws(() => channelBase("0.01"), /IK_IDE_UPDATE_BASE_URL/);
  }
  process.env.IK_IDE_UPDATE_BASE_URL = "https://updates.example.org/ik/";
  assert.equal(channelBase("0.01"), "https://updates.example.org/ik");
  assert.equal(channelBase("0.02-beta.1"), "https://updates.example.org/ik/beta");
  process.env.IK_IDE_UPDATE_BASE_URL = "https://github.com/2154355737/ik-ide/releases";
  assert.equal(channelBase("0.01"), "https://github.com/2154355737/ik-ide/releases/download/updates-stable");
  assert.equal(channelBase("0.02-beta.1"), "https://github.com/2154355737/ik-ide/releases/download/updates-beta");
});
