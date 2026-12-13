// 只有同一次 main 提交通过全部质量门禁后，才创建标签并显式触发发布。
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { workspaceVersion } from "./version.mjs";

const checks = [".github/workflows/ik-check.yml", ".github/workflows/ik-test.yml"];

export function checksPassed(runs, sha) {
  return checks.every((path) => {
    const latest = runs.filter((run) => run.path === path && run.head_sha === sha && run.event === "push" && run.head_branch === "main")
      .sort((a, b) => b.id - a.id)[0];
    return latest?.status === "completed" && latest.conclusion === "success";
  });
}

export function releaseDecision({ sha, tagSha, published, running }) {
  if (published) return "skip";
  if (tagSha && tagSha !== sha) throw new Error("版本标签已指向其他提交；请升级 VERSION 和发行说明，不得移动已有标签");
  if (running) return "skip";
  return tagSha ? "dispatch" : "create-and-dispatch";
}

function gh(args, input) {
  return execFileSync("gh", args, { encoding: "utf8", input, maxBuffer: 16 * 1024 * 1024, stdio: ["pipe", "pipe", "pipe"] });
}

function optionalApi(path) {
  try { return JSON.parse(gh(["api", path])); }
  catch (error) {
    if (/\(HTTP 404\)/.test(String(error.stderr))) return undefined;
    throw error;
  }
}

export function resolveTagSha(repo, tag, api = optionalApi) {
  // ref 接口对不存在的标签返回 404；commits 接口则返回 422，不能直接用来探测存在性。
  if (!api(`repos/${repo}/git/ref/tags/${encodeURIComponent(tag)}`)) return undefined;
  return api(`repos/${repo}/commits/${encodeURIComponent(`refs/tags/${tag}`)}`).sha;
}

function main() {
  const repo = process.env.GH_REPO;
  const sha = process.env.EXPECTED_SHA;
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo ?? "") || !/^[0-9a-f]{40}$/.test(sha ?? "")) throw new Error("缺少仓库或不可变提交标识");
  const actual = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim();
  if (actual !== sha) throw new Error("工作区与待发布提交不一致");
  const runs = JSON.parse(gh(["api", `repos/${repo}/actions/runs?head_sha=${sha}&event=push&per_page=100`, "--paginate", "--slurp"]))
    .flatMap((page) => page.workflow_runs);
  if (!checksPassed(runs, sha)) {
    console.log("等待同一提交的检查和三平台测试全部通过。");
    return;
  }
  // 不让较旧提交在新提交入库后自动成为最新版本。
  const mainHead = JSON.parse(gh(["api", `repos/${repo}/git/ref/heads/main`])).object.sha;
  if (mainHead !== sha) { console.log("main 已更新，跳过过期提交。"); return; }
  const tag = `v${workspaceVersion()}`;
  const tagSha = resolveTagSha(repo, tag);
  const release = optionalApi(`repos/${repo}/releases/tags/${encodeURIComponent(tag)}`);
  const releases = JSON.parse(gh(["api", `repos/${repo}/actions/workflows/ik-release.yml/runs?head_sha=${sha}&per_page=100`])).workflow_runs;
  const decision = releaseDecision({ sha, tagSha, published: release && !release.draft,
    running: releases.some((run) => run.status !== "completed") });
  if (decision === "skip") { console.log(`${tag} 已发布或正在发布。`); return; }
  if (decision === "create-and-dispatch") {
    gh(["api", "--method", "POST", `repos/${repo}/git/refs`, "--input", "-"], JSON.stringify({ ref: `refs/tags/${tag}`, sha }));
  }
  // GITHUB_TOKEN 创建的标签不会再触发 push 工作流，因此必须显式 dispatch。
  gh(["workflow", "run", "ik-release.yml", "--repo", repo, "--ref", tag]);
  console.log(`已为 ${sha} 启动 ${tag} 的完整构建与自动发布。`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
