<!-- PR 以 main 为目标分支，标题和提交信息使用简体中文，例如：
     修复撤销后的光标位置。类型前缀可选，遵循 CONTRIBUTING.md。 -->

## Summary

<!-- 说明变更内容和原因，关联解决的 Issue，例如 Fixes #123。
     按 CONTRIBUTING.md 先创建 Issue，不要声称存在未配置的自动转草稿规则。 -->

## Change type

- [ ] Bug fix
- [ ] Feature
- [ ] Performance
- [ ] Refactor
- [ ] Documentation
- [ ] Build / tooling

## Verification

<!-- 只勾选实际执行的检查，注明平台、命令和结果。
     配置或文档变更也应区分静态检查、云端 CI 与真实设备验证；未执行项请注明不适用或未验证。 -->

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace --locked --no-fail-fast`
- [ ] Tested by hand on: <!-- macOS / Linux / Windows -->

## Screenshots

<!-- For visible changes, add before and after screenshots. Delete this section otherwise. -->

## Checklist

- [ ] The change is focused and does not include unrelated refactoring or formatting.
- [ ] Tests cover the fixed bug or the new behavior.
- [ ] New interface text is added in both English and Simplified Chinese.
- [ ] Startup time, memory use, and large files are not made slower (run `cargo xtask bench` when in doubt).
