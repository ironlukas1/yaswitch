use std::collections::HashMap;

use yaswitch::core::result::ReasonCode;
use yaswitch::core::template_engine::{
    CommentStyle, has_managed_block, inject_managed_block, read_config_key, render_template,
    set_config_key,
};

#[test]
fn template_renders_expected_values() {
    let template = "background={{base00}}\nforeground={{base05}}";

    let mut context = HashMap::new();
    context.insert("base00".to_string(), "#000000".to_string());
    context.insert("base05".to_string(), "#f5f5f5".to_string());

    let rendered = render_template(template, &context).expect("expected template to render");

    assert_eq!(rendered, "background=#000000\nforeground=#f5f5f5");
}

#[test]
fn marker_injection_replaces_only_managed_block() {
    let original = "user_setting=yes\n# yaswitch:begin\nold=1\n# yaswitch:end\ncustom_tail=true\n";
    let updated = inject_managed_block(original, "new=2", false, CommentStyle::Hash)
        .expect("expected managed block replacement");

    assert!(updated.contains("user_setting=yes"));
    assert!(updated.contains("custom_tail=true"));
    assert!(updated.contains("new=2"));
    assert!(!updated.contains("old=1"));
}

#[test]
fn marker_injection_appends_block_when_allowed() {
    let original = "existing=value\n";
    let updated = inject_managed_block(original, "generated=true", true, CommentStyle::Hash)
        .expect("expected managed block append");

    assert!(updated.contains("existing=value"));
    assert!(updated.contains("# yaswitch:begin"));
    assert!(updated.contains("generated=true"));
    assert!(updated.contains("# yaswitch:end"));
}

#[test]
fn marker_injection_rejects_when_append_disallowed() {
    let original = "existing=value\n";
    let error = inject_managed_block(original, "generated=true", false, CommentStyle::Hash)
        .expect_err("expected append-disabled injection to fail");

    assert_eq!(error.code(), ReasonCode::MarkerNotFoundAppendDisabled);
}

#[test]
fn template_render_rejects_missing_values() {
    let template = "fg={{base05}}\nbg={{base00}}\naccent={{base08}}";
    let mut context = HashMap::new();
    context.insert("base05".to_string(), "#f5f5f5".to_string());
    context.insert("base00".to_string(), "#101010".to_string());

    let error = render_template(template, &context)
        .expect_err("expected rendering to fail for missing key");

    assert_eq!(error.code(), ReasonCode::TemplateKeyMissing);
}

#[test]
fn css_files_get_block_comment_markers() {
    let original = "#waybar { font-size: 16px; }\n";
    let updated = inject_managed_block(
        original,
        "@import \"yaswitch.css\";",
        true,
        CommentStyle::Block,
    )
    .expect("expected css managed block append");

    assert!(updated.contains("/* yaswitch:begin */"));
    assert!(updated.contains("/* yaswitch:end */"));
    // A `#` marker would be parsed as a CSS id selector and break the file.
    assert!(!updated.contains("# yaswitch"));
    assert!(has_managed_block(&updated, CommentStyle::Block));
    assert!(!has_managed_block(&updated, CommentStyle::Hash));
}

#[test]
fn block_and_hash_markers_do_not_collide() {
    let hash_file = inject_managed_block("a=1\n", "managed", true, CommentStyle::Hash)
        .expect("expected hash block");

    assert!(!has_managed_block(&hash_file, CommentStyle::Block));
}

#[test]
fn set_config_key_rewrites_only_the_matching_line() {
    let original = "#comment = keep\ncolor_theme = \"old.theme\"\nvim_keys = True\n";
    let updated =
        set_config_key(original, "color_theme", "\"new.theme\"").expect("expected key rewrite");

    assert!(updated.contains("color_theme = \"new.theme\""));
    assert!(updated.contains("vim_keys = True"));
    assert!(updated.contains("#comment = keep"));
    assert!(!updated.contains("old.theme"));
}

#[test]
fn set_config_key_fails_when_the_key_is_absent() {
    let error = set_config_key("other = 1\n", "color_theme", "\"x\"")
        .expect_err("expected a missing key to fail rather than append blindly");

    assert_eq!(error.code(), ReasonCode::MarkerNotFoundAppendDisabled);
}

#[test]
fn read_config_key_ignores_commented_lines() {
    let content = "# color_theme = \"commented\"\ncolor_theme = \"real\"\n";

    assert_eq!(
        read_config_key(content, "color_theme").as_deref(),
        Some("\"real\"")
    );
    assert_eq!(read_config_key(content, "missing"), None);
}

#[test]
fn a_value_that_looks_like_a_placeholder_is_left_alone() {
    let context = HashMap::from([
        ("path".to_string(), "/w/{{base00}}.png".to_string()),
        ("base00".to_string(), "#000000".to_string()),
    ]);

    let rendered = render_template("bg {{path}} {{base00}}", &context).expect("expected render");
    assert_eq!(rendered, "bg /w/{{base00}}.png #000000");
}
