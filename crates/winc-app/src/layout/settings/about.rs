//! 「关于」页的几何与内容：产品信息、版本号与各链接。

use winc_i18n::t;

use super::Setting;
use crate::layout::{SETTINGS_GLYPH_PAD, SETTINGS_LOGO};
use cpui_render::Rect;

/// 原项目的地址；只用于署名，不是 ik-ide 的发布地址。
const UPSTREAM_URL: &str = "https://github.com/DEEIX-AI/Winc";

/// 本次构建对应的源代码仓库；本地构建可以不配置。
pub(crate) fn repository_url() -> Option<&'static str> {
    option_env!("IK_IDE_REPOSITORY")
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
}

/// 链接文字与其后外链箭头之间的距离，加上箭头的宽度（逻辑像素）。
pub const LINK_ICON_W: f32 = 6.0 + 9.0;

/// 产品名称：用于「关于」页、开始页、未打开目录时的窗口标题与命令行版本信息。
pub const PRODUCT_NAME: &str = "ik-ide";

/// 「关于」页顶部的应用图标、名称、版本和署名，水平居中。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProductParts {
    /// 产品图标，边长 [`SETTINGS_LOGO`]。
    pub logo: Rect,
    /// 名称所在的行。
    pub name: Rect,
    /// 版本号所在的行。
    pub version: Rect,
    /// 维护者署名所在的行，不可点击。
    pub maintainer: Rect,
    /// 原版权和许可声明所在的行，不可点击。
    pub legal: Rect,
}

impl ProductParts {
    /// 根据产品信息一行 `row` 计算各部分的位置（见 [`SETTINGS_PRODUCT_H`]）。
    pub fn new(row: Rect) -> ProductParts {
        let x = (row.x + (row.w - SETTINGS_LOGO) / 2.0).round();
        let logo = Rect::new(x, row.y + 16.0, SETTINGS_LOGO, SETTINGS_LOGO);
        let name = Rect::new(row.x, logo.bottom() + 8.0, row.w, 26.0);
        let version = Rect::new(row.x, name.bottom() + 2.0, row.w, 22.0);
        let maintainer = Rect::new(row.x, version.bottom() + 3.0, row.w, 19.0);
        let legal = Rect::new(row.x, maintainer.bottom(), row.w, 18.0);
        ProductParts {
            logo,
            name,
            version,
            maintainer,
            legal,
        }
    }

    /// 返回版本号实际占的区域：宽为文字宽 `text_w` 加左右各 10 的内边距，水平居中；悬停底色和
    /// 点击范围都取这一块。
    pub fn version_area(&self, text_w: f32) -> Rect {
        let w = (text_w + 20.0).min(self.version.w);
        let x = self.version.x + (self.version.w - w) / 2.0;
        Rect::new(x, self.version.y, w, self.version.h)
    }
}

/// 返回「关于」页顶部版本号一行的文字，例如「版本 0.1.368 (arm64)」。
pub fn version_line() -> String {
    t!("settings-version-line", version = version_label())
}

/// 返回「关于」页的原版权与许可声明，许可证取自 `Cargo.toml` 的 `license`。
///
/// 与「开源许可」一行可打开的全文一起，构成交互界面应显示的法律声明（GPL 第 0 条）。
pub fn legal_line() -> String {
    t!("settings-legal", license = env!("CARGO_PKG_LICENSE"))
}

/// 返回「关于」页中链接的显示名；不是链接时返回 `None`。
pub fn about_value(setting: Setting) -> Option<String> {
    let text = match setting {
        Setting::ReleaseNotes => return Some(t!("settings-release-notes-view").to_owned()),
        Setting::Repository => repository_url()?,
        Setting::Upstream => UPSTREAM_URL,
        Setting::License => env!("CARGO_PKG_LICENSE"),
        _ => return None,
    };
    let text = text.trim_end_matches('/').trim_start_matches("https://");
    Some(text.strip_prefix("github.com/").unwrap_or(text).to_owned())
}

/// 返回「关于」页中的外部链接地址。许可证与更新日志在应用内打开。
pub fn about_link(setting: Setting) -> Option<&'static str> {
    match setting {
        Setting::Repository => repository_url(),
        Setting::Upstream => Some(UPSTREAM_URL),
        _ => None,
    }
}

/// 返回链接实际占的区域：右缘与控件 `control` 对齐，宽为内容宽 `content` 加左右内边距，不超过
/// 控件；悬停底色和点击范围都取这一块。
pub fn value_area(control: Rect, content: f32) -> Rect {
    let w = (content + 10.0 + SETTINGS_GLYPH_PAD).min(control.w);
    Rect::new(control.right() - w, control.y, w, control.h)
}

/// 「关于」页的版本号：版本和处理器架构，例如「0.1.368 (arm64)」。
pub fn version_label() -> String {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    };
    format!("{} ({arch})", winc_version::VERSION)
}
