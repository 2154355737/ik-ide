import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const workflow = (name) => readFileSync(new URL(`../../.github/workflows/${name}`, import.meta.url), "utf8");

test("打包工作流显式声明密钥，所有调用方逐项传递而不继承无关密钥", () => {
  const caller = workflow("ik-release.yml");
  for (const platform of ["linux", "macos", "windows", "arch-repo"]) {
    const target = workflow(`ik-release-${platform}.yml`);
    const names = [...new Set([...target.matchAll(/\$\{\{ secrets\.([A-Z_]+) \}\}/g)]
      .map((match) => match[1]).filter((name) => name !== "GITHUB_TOKEN"))];
    for (const name of names) {
      assert.match(target, new RegExp(`      ${name}:\\n        required: (?:true|false)`));
    }
    const calls = caller.split(/(?=^  [\w-]+:\n)/m)
      .filter((block) => block.includes(`uses: ./.github/workflows/ik-release-${platform}.yml`));
    assert.equal(calls.length, platform === "arch-repo" ? 1 : 2);
    for (const call of calls) {
      assert.doesNotMatch(call, /secrets: inherit/);
      for (const name of names) {
        assert.ok(call.includes(`      ${name}: \${{ secrets.${name} }}`), `${platform} 未传递 ${name}`);
      }
    }
    if (platform !== "arch-repo") {
      assert.match(target, /IK_IDE_UPDATE_PRIVATE_KEY:\n        required: true/);
      assert.match(target, /if: startsWith\(github\.ref, 'refs\/tags\/v'\)/);
    }
  }
});
