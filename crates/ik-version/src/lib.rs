//! 产品版本号。
//!
//! `VERSION` 是界面、命令行和发布标签使用的产品版本。需要三段数字的工具使用工作区 Cargo 版本，
//! 由发布检查核对它和产品版本是否一致。

#[cfg(test)]
mod tests;

/// 对外发布的产品版本号，例如 `0.01`。
pub const VERSION: &str = include_str!("../../../VERSION").trim_ascii();

/// 供需要三段数字的原生包使用的核心版本，例如 `0.1.0`。
pub const NUMERIC_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    ".",
    env!("CARGO_PKG_VERSION_PATCH")
);

/// 含预发布标记的规范版本，用于 Sparkle 比较版本。
pub const SEMVER: &str = env!("CARGO_PKG_VERSION");
