//! 引用标记只影响回复的展示和复制，不改写服务端原文。

use super::*;
use ik_config::Json;

fn chat(name: &str) -> App {
    let mut app = app_with(&sample_folder(name), true);
    app.config.agent_enabled = Some(true);
    assert!(app.run_action(Action::ToggleAgent));
    app
}

#[test]
fn codex_citations_do_not_leak_into_rendered_or_copied_replies() {
    let mut app = chat("codex-citations");
    let answer = "修复完成。citeturn451239view1turn451239view2\n\n[查看文件](src/main.rs#L2)";
    app.agent.chat.session.add(Role::Codex, answer);
    shoot_if_asked(&mut app, "codex-citations");

    let text = transcript_text(&mut app);
    assert!(!text.contains("turn451239"), "{text}");
    assert!(!text.contains(['\u{e200}', '\u{e201}', '\u{e202}']));
    assert!(text.contains("修复完成。") && text.contains("查看文件"));
    assert_eq!(app.agent.chat.transcript_links.len(), 1);
    let key = app.agent.chat.session.history.back().unwrap().key;
    app.press_agent(Control::CopyBubble(key));
    assert_eq!(
        app.clipboard.text().as_deref(),
        Some("修复完成。\n\n[查看文件](src/main.rs#L2)")
    );
    assert_eq!(app.agent.chat.session.history.back().unwrap().text, answer);
}

#[test]
fn codex_stream_hides_citation_fragments_and_keeps_following_text() {
    let mut app = chat("codex-citation-stream");
    app.agent.chat.session.begin_test_turn("Explain");
    let mut source = String::new();
    for delta in ["结果。", "", "ci", "teturn451239", "view1", "后续正文。"] {
        source.push_str(delta);
        let message = format!(
            r#"{{"method":"item/agentMessage/delta","params":{{"threadId":"fixture","turnId":"fixture","itemId":"answer","delta":{}}}}}"#,
            Json::String(delta.into()).compact()
        );
        app.agent_message(0, &Json::parse(&message).unwrap());
        paint(&mut app);
        let text = transcript_text(&mut app);
        assert!(
            !text.contains(['\u{e200}', '\u{e201}', '\u{e202}']),
            "{text}"
        );
        assert!(!text.contains("turn451239"), "{text}");
        assert!(text.contains("结果。"));
        assert_eq!(app.agent.chat.session.history.back().unwrap().text, source);
    }
    assert!(transcript_text(&mut app).contains("后续正文。"));
}

#[test]
fn codex_citation_examples_in_code_and_user_messages_remain_literal() {
    let mut app = chat("codex-citation-code");
    let marker = "citeturn451239view1";
    let answer = format!("行内：`{marker}`\n\n```text\n{marker}\n```\n\n正文。{marker}");
    app.agent.chat.session.add(Role::User, marker);
    app.agent.chat.session.add(Role::Codex, &answer);
    paint(&mut app);
    let text = transcript_text(&mut app);
    assert_eq!(text.matches(marker).count(), 3, "{text}");
    let key = app.agent.chat.session.history.back().unwrap().key;
    app.press_agent(Control::CopyBubble(key));
    assert_eq!(
        app.clipboard.text().as_deref(),
        Some(format!("行内：`{marker}`\n\n```text\n{marker}\n```\n\n正文。").as_str())
    );
}
