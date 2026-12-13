import assert from "node:assert/strict";
import test from "node:test";
import { checksPassed, releaseDecision } from "./auto-release.mjs";

const sha = "a".repeat(40);
const run = (path, extra = {}) => ({ id: 1, path: `.github/workflows/ik-${path}.yml`, head_sha: sha,
  head_branch: "main", event: "push", status: "completed", conclusion: "success", ...extra });

test("同一 main 提交的检查与测试必须同时通过", () => {
  assert.equal(checksPassed([run("check"), run("test")], sha), true);
  assert.equal(checksPassed([run("check")], sha), false);
  for (const extra of [{ conclusion: "failure" }, { status: "in_progress" }, { event: "pull_request" },
    { head_sha: "b".repeat(40) }, { head_branch: "feature" }]) {
    assert.equal(checksPassed([run("check"), run("test", extra)], sha), false);
  }
  assert.equal(checksPassed([run("check"), run("test"), run("test", { id: 2, conclusion: "failure" })], sha), false);
});

test("版本发布可重试，但不可覆盖或移动已有版本", () => {
  assert.equal(releaseDecision({ sha }), "create-and-dispatch");
  assert.equal(releaseDecision({ sha, tagSha: sha }), "dispatch");
  assert.equal(releaseDecision({ sha, tagSha: sha, published: true }), "skip");
  assert.equal(releaseDecision({ sha, tagSha: "b".repeat(40), published: true }), "skip");
  assert.equal(releaseDecision({ sha, running: true }), "skip");
  assert.throws(() => releaseDecision({ sha, tagSha: "b".repeat(40) }), /不得移动/);
});
