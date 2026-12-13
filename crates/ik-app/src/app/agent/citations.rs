//! 网页引用编号没有随 App Server 正文提供来源地址；展示时略去不可解析的标记。

use std::borrow::Cow;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

const PREFIX: &str = "\u{e200}cite\u{e202}";
const END: char = '\u{e201}';

/// 保留 Markdown 和代码原文；流式回复末尾尚未完整到达的引用也不展示。
pub(crate) fn display_text(body: &str) -> Cow<'_, str> {
    if !body.contains('\u{e200}') {
        return Cow::Borrowed(body);
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut code = false;
    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Text(_) if !code => {
                let mut offset = range.start;
                while let Some(found) = body[offset..range.end].find('\u{e200}') {
                    let start = offset + found;
                    let tail = &body[start..range.end];
                    let end = if let Some(content) = tail.strip_prefix(PREFIX) {
                        content
                            .find(END)
                            .map(|end| start + PREFIX.len() + end + END.len_utf8())
                            .or_else(|| {
                                // 只隐藏消息末尾的编号片段，不吞掉损坏标记之后的普通正文。
                                (range.end == body.len()
                                    && content.chars().all(|ch| {
                                        ch.is_ascii_alphanumeric()
                                            || matches!(ch, '_' | '-' | '.' | '\u{e202}')
                                    }))
                                .then_some(range.end)
                            })
                    } else {
                        (range.end == body.len() && PREFIX.starts_with(tail)).then_some(range.end)
                    };
                    if let Some(end) = end {
                        out.push_str(&body[copied..start]);
                        copied = end;
                        offset = end;
                    } else {
                        offset = start + '\u{e200}'.len_utf8();
                    }
                }
            }
            _ => {}
        }
    }
    if copied == 0 {
        Cow::Borrowed(body)
    } else {
        out.push_str(&body[copied..]);
        Cow::Owned(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_normal_markdown_and_unknown_markers_unchanged() {
        for body in [
            "**正文** [来源](https://example.com) ☆",
            "其他标记 unknownvalue 保留。",
            "损坏引用 citeturn1view0 后面的正文不丢失。",
            "不完整引用 citeturn1view0\n\n下一段。",
            "`citeturn1view0`",
            "    citeturn1view0\n",
        ] {
            assert!(matches!(display_text(body), Cow::Borrowed(_)), "{body}");
        }
    }

    #[test]
    fn removes_adjacent_citations_in_markdown_containers() {
        let marker = "citeturn1view0";
        let body = format!("## 标题{marker}\n\n- **条目{marker}{marker}**\n\n> 引用{marker}\n");
        assert_eq!(display_text(&body), "## 标题\n\n- **条目**\n\n> 引用\n");
    }
}
