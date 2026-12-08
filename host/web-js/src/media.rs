//! Static `@media` CSS rule projection and deduplication for the web JS target
//! (LLP 1048.003 D3, reopened 2026-11-30, expo/exact#2256).

use exact_kernel::{NodeRef, NodeType, StyleId, StyleMask, StyleProps};
use exact_plan::{NodesId, Plan};
use exact_runner::bridge;
use exact_web::host::template::{button_size_words, is_native_button, mark_padding, Parts};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// Deduplicated table of `@media` rule sets emitted into `app.css` after `.cN`
/// and before `:hover` / `:focus-visible` looks.
#[derive(Default)]
pub(crate) struct Table {
    sets: Vec<(Vec<(String, String)>, bool)>,
    index: HashMap<(Vec<(String, String)>, bool), usize>,
    node_ids: BTreeMap<u32, usize>,
}

impl Table {
    /// Intern a node's media rules, recording its plan node id and returning
    /// the 1-based `data-exact-media` id when non-empty.
    pub(crate) fn intern(
        &mut self,
        node: u32,
        rules: &[(String, String)],
        is_root: bool,
    ) -> Option<usize> {
        let entries: Vec<(String, String)> = rules
            .iter()
            .filter(|(_, decls)| !decls.is_empty())
            .cloned()
            .collect();
        if entries.is_empty() {
            return None;
        }
        let key = (entries, is_root);
        let at = match self.index.get(&key) {
            Some(at) => *at,
            None => {
                let at = self.sets.len();
                self.sets.push(key.clone());
                self.index.insert(key, at);
                at
            }
        };
        let id = at + 1;
        self.node_ids.insert(node, id);
        Some(id)
    }

    /// The `data-exact-media` ids with a rule that `declares`.
    pub(crate) fn ids<'a>(
        &'a self,
        declares: impl Fn(&str) -> bool + 'a,
    ) -> impl Iterator<Item = usize> + 'a {
        let sets = self.sets.iter().enumerate();
        sets.filter(move |(_, (entries, _))| entries.iter().any(|(_, decls)| declares(decls)))
            .map(|(at, _)| at + 1)
    }

    /// Each node's `data-exact-media` id, for the node table (`node_table.rs`).
    pub(crate) fn node_ids(&self) -> &BTreeMap<u32, usize> {
        &self.node_ids
    }

    /// Emit all `@media` blocks in source cascade order.
    pub(crate) fn css(&self, use_targets: &crate::svg_use::UseTargets) -> String {
        let mut out = String::new();
        for (i, (entries, is_root)) in self.sets.iter().enumerate() {
            let id = i + 1;
            let in_use = use_targets.has_media(id);
            for (cond, decls) in entries {
                if decls.is_empty() {
                    continue;
                }
                if in_use {
                    let use_sel = crate::svg_use::SELECTOR;
                    let _ = write!(
                        out,
                        "@media {cond}{{#exact-root#exact-root [data-exact-media=\"{id}\"],{use_sel}[data-exact-media=\"{id}\"]{{{decls}}}}}"
                    );
                } else {
                    let _ = write!(
                        out,
                        "@media {cond}{{#exact-root#exact-root [data-exact-media=\"{id}\"]{{{decls}}}}}"
                    );
                }
                if *is_root {
                    let canvas = crate::canvas::rule(decls);
                    if !canvas.is_empty() {
                        let _ = write!(out, "@media {cond}{{{canvas}}}");
                    }
                }
            }
        }
        out
    }
}

/// Whether node `i` has any dynamic binding (excluding text-only when `only_text`) or `@media` rule.
pub(crate) fn has_dynamic_or_media(plan: &Plan, i: usize, only_text: bool) -> bool {
    !plan.media_for(NodesId(i as u32)).is_empty()
        || plan
            .nodes
            .get(i)
            .unwrap()
            .bindings
            .iter()
            .map(|b| plan.binding(b))
            .any(|b| {
                crate::style::literal(plan, plan.code(b.expr)).is_none()
                    && !(only_text
                        && b.kind == exact_plan::BindingKind::Prop
                        && b.id == exact_kernel::PropId::Text as u16)
                    && (only_text || b.kind == exact_plan::BindingKind::Style)
            })
}

/// Populate `parts.media` for plan node `node_idx` from `plan.media`, lowering each rule's
/// literal style rows through `exact_web::css::css_text_relative` (preserving theme sentinels
/// for `modes.rs` substitution and explicit CSS-wide keywords like `unset`).
///
/// A native button's rule also says each size or padding word its rows write, a clear included,
/// as `--exact-said-<word>: ;`. neutral.css reads that token as it reads the marks `element.rs`
/// writes for a literal row: an attribute cannot follow the window's width.
pub(crate) fn populate(
    plan: &Plan,
    node_idx: usize,
    node: NodeRef<'_>,
    parts: &mut Parts,
) -> Result<(), String> {
    let rows = plan.media_for(NodesId(node_idx as u32));
    if rows.is_empty() {
        return Ok(());
    }
    let native_button = is_native_button(node.node_type, node.props);
    let fonts = exact_web::host::template::font_names(plan);
    let keyframes = bridge::keyframes(plan);
    for m in rows {
        let mut patch = StyleProps::default();
        let mut clears = Vec::new();
        let mut written = StyleMask::default();
        for row in m.bindings.iter().map(|b| plan.binding(b)) {
            let v = crate::style::literal(plan, plan.code(row.expr))
                .ok_or_else(|| format!("node {node_idx}: `@media` row must be literal"))?;
            // The rule's last declaration of a row is the one it holds, as the
            // runner applies them in order (`fold_into_doc`).
            let style = if bridge::unsets(row.id, &v) {
                // A form the browser has no counterpart for clears nothing (LLP 1123 D17)
                let style = StyleId::from_bit(row.id as u32);
                if let Some(style) = style {
                    patch.clear(StyleMask::of(style));
                }
                if let Some(style) =
                    style.filter(|s| exact_web::css::browserless_form(*s).is_none())
                {
                    // An empty value clears as `unset` does: a declaration
                    // with no value is invalid, and the browser drops it.
                    let kw = (v.as_str().map(str::trim)).filter(|kw| !kw.is_empty());
                    clears.retain(|(c, _)| *c != style);
                    clears.push((style, kw.unwrap_or("unset").to_string()));
                }
                style
            } else {
                let style = bridge::set_binding_style(&mut patch, &row, &v, plan)
                    .map_err(|e| format!("node {node_idx}: `@media` style error: {e:?}"))?;
                clears.retain(|(c, _)| *c != style);
                Some(style)
            };
            if let Some(style) = style.filter(|_| native_button && row.written) {
                written.set(style);
            }
        }
        let _ = keyframes.resolve(&mut patch.animation);
        let _ = keyframes.resolve(&mut patch.rare.exit_animation);
        let (mut css, skipped) = exact_web::css::css_text_relative(&patch, &fonts);
        // A rule's forms with no browser counterpart are warned for with the node's own (LLP 1123 D17)
        (parts.skipped).extend(
            (skipped.into_iter())
                .filter(|s| s.reason == exact_web::css::NO_BROWSER_FORM)
                .map(|s| (s.row.name().to_string(), s.reason)),
        );
        // A side's clear names the property the rule's values would: the
        // logical one where the rule writes its pair logically (`patch`).
        // A cleared side is written, so an unmarked pair is not taken for
        // one its author left unsaid.
        if patch.mask.has(StyleId::ControlSize)
            && exact_web::css::control_size::touch_floor(match patch.get(StyleId::ControlSize) {
                exact_kernel::RowValue::Enum(s) => s,
                _ => "",
            })
            .is_none()
        {
            css.push_str("--exact-touch-floor:initial;");
        }
        for (style, _) in &clears {
            patch.written.set(*style);
        }
        for (style, kw) in clears {
            match style {
                StyleId::ControlSize | StyleId::ControlCornerStyle => {
                    css.push_str(&crate::style::clear_css(style, false, false));
                }
                _ => {
                    let property = exact_web::css::inline_side(&patch, style)
                        .map_or_else(|| crate::style::css_property(style), String::from);
                    let _ = write!(css, "{property}:{kw};");
                }
            }
        }
        if native_button {
            for word in button_size_words(written) {
                let _ = write!(css, "--exact-said-{word}: ;");
            }
        }
        parts.media.push((m.to_css(), css));
    }
    Ok(())
}

/// Appends to each bare button's `@media` rules the copies of their inline
/// padding that a checked menu's mark column reads (`mark_padding`), as its
/// class carries them, and projects `font-size` on `select`/`input` controls
/// that declare `-exact-control-size` (clamping authored sizes to
/// `--exact-control-floor` and yielding implied sizes to
/// `--exact-control-size-used`, LLP 1069.011.001 D8, LLP 1104 D3). Runs after
/// a development build writes its tokens' `var()`s (`modes.rs`).
pub(crate) fn mark(plan: &Plan, parts: &mut [Option<Parts>]) {
    debug_assert_eq!(plan.nodes.len(), parts.len(), "one part per node");
    for (i, (node, p)) in plan.nodes.iter().zip(parts).enumerate() {
        if let Some(part) = p.as_mut() {
            if matches!(part.tag.as_str(), "input" | "select")
                && exact_web::css::control_size::has_control_size(plan, NodesId(i as u32))
            {
                let written_font = node
                    .bindings
                    .iter()
                    .map(|b| plan.binding(b))
                    .filter(|b| {
                        b.kind == exact_plan::BindingKind::Style
                            && b.id == StyleId::FontSize as u16
                            && crate::style::binding_literal(plan, b).is_some()
                    })
                    .last()
                    .is_some_and(|b| b.written);
                part.css = exact_web::css::control_size::control_font_size(&part.css, written_font);
                for (_, decls) in &mut part.media {
                    *decls = exact_web::css::control_size::clamp_font_size(decls);
                }
            }
        }
        if NodeType::from_wire(node.node_type) != Some(NodeType::Pressable) {
            continue;
        }
        for (_, decls) in p.iter_mut().flat_map(|p| &mut p.media) {
            let copies = mark_padding(decls);
            let start = copies.contains("--exact-padding-inline-start:");
            let both = copies.contains("--exact-padding-left:")
                && copies.contains("--exact-padding-right:");
            // A rule names its pair's sides one way (`exact_web::css::inline_side`).
            debug_assert!(!(start && both), "{decls}");
            decls.push_str(&copies);
            // neutral.css reads a physical side's copy before the logical
            // start's, so a rule voids the copies of the other form that the
            // class or an earlier rule wrote. A logical start then holds in
            // either direction, and a clear of both physical sides leaves the
            // mark the sheet's padding, as the same clear alone does.
            if start {
                decls.push_str("--exact-padding-left:initial;--exact-padding-right:initial;");
            }
            if both {
                decls.push_str("--exact-padding-inline-start:initial;");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn emits_deduplicated_media_css_after_base_before_hover_with_root_canvas_and_unset() {
        let plan = contract::compile(
            r##"component App
  view
    column testId="root" background-color="#ffffff" padding=12
      @media (min-width: 900px)
        background-color="#111111"
        padding=32
      button testId="a" background-color="#222222" padding-left=8
        @media (min-width: 900px)
          padding-left=24
          border-left-width="unset"
        :hover
          background-color="#333333"
        text "A"
      button testId="b" background-color="#222222" padding-left=8
        @media (min-width: 900px)
          padding-left=24
          border-left-width="unset"
        :hover
          background-color="#333333"
        text "B"
"##,
        )
        .unwrap();
        let out = crate::emit::emit(&plan, false, false).unwrap();
        let base_at = out
            .css
            .find("#exact-root#exact-root{.c")
            .expect("base class block");
        let media_at = out
            .css
            .find("@media (min-width:900px){#exact-root#exact-root [data-exact-media=\"1\"]")
            .expect("media rule for root");
        let hover_at = out.css.find(":hover").expect("hover look rule");
        assert!(
            base_at < media_at,
            "media must follow base classes: {}",
            out.css
        );
        assert!(
            media_at < hover_at,
            "media must precede :hover looks: {}",
            out.css
        );
        // Root background-color mirrors onto :root canvas rule inside @media.
        assert!(
            out.css.contains(
                "@media (min-width:900px){:root{--exact-root-background:rgba(17,17,17,1);}}"
            ),
            "root canvas mirror missing: {}",
            out.css
        );
        // Two buttons with identical media rules share data-exact-media="2" (no "3").
        assert!(
            out.css.contains("[data-exact-media=\"2\"]")
                && !out.css.contains("[data-exact-media=\"3\"]"),
            "media rule sets should deduplicate: {}",
            out.css
        );
        // `unset` emits an explicit CSS declaration.
        assert!(
            out.css.contains("border-left-width:unset;"),
            "unset declaration missing: {}",
            out.css
        );
        // `.gen/nodes.json` records each plan node's 1-based `data-exact-media` id.
        let nodes: serde_json::Value = serde_json::from_str(&out.nodes).unwrap();
        let media = nodes["media"].as_object().expect("media table");
        assert_eq!(media.len(), 3, "{nodes}");
        let ids: Vec<u64> = media.values().map(|v| v.as_u64().unwrap()).collect();
        assert_eq!(ids.iter().filter(|&&id| id == 1).count(), 1, "{nodes}");
        assert_eq!(ids.iter().filter(|&&id| id == 2).count(), 2, "{nodes}");
    }

    #[test]
    fn substitutes_theme_tokens_inside_media_rules() {
        let plan = contract::compile(
            r##"theme
  surface = "light-dark(#ffffff, #101010)"
  accent = "light-dark(#0055cc, #66aaff)"

component App
  view
    box testId="panel" background-color="surface"
      @media (min-width: 900px)
        background-color="accent"
      text "Themed"
"##,
        )
        .unwrap();
        let out = crate::emit::emit(&plan, false, false).unwrap();
        assert!(
            out.css.contains(
                "@media (min-width:900px){#exact-root#exact-root [data-exact-media=\"1\"]"
            ),
            "media rule missing: {}",
            out.css
        );
        assert!(
            out.css.contains("light-dark(") || out.css.contains("var(--"),
            "theme token resolution missing: {}",
            out.css
        );
    }

    #[test]
    fn marks_written_button_sizes_and_padding_once_per_rule() {
        let plan = contract::compile(
            r#"component App
  view
    column
      button "Native"
        @media (min-width: 900px)
          height="unset"
          max-height=56
          width=80
          padding=4
        @media (min-width: 1200px)
          width=100
      box
        @media (min-width: 900px)
          height="unset"
          max-height=56
          width=80
          padding=4
"#,
        )
        .unwrap();
        let out = crate::emit::emit(&plan, false, false).unwrap();
        let declarations: Vec<_> = out
            .css
            .split("@media ")
            .skip(1)
            .map(|rule| {
                rule.splitn(3, '{')
                    .nth(2)
                    .unwrap()
                    .split('}')
                    .next()
                    .unwrap()
            })
            .collect();
        assert_eq!(declarations.len(), 3, "{}", out.css);
        assert!(declarations[0].contains("height:unset;"), "{}", out.css);
        assert!(declarations[1].contains("width:100px;"), "{}", out.css);
        assert!(declarations[2].contains("height:unset;"), "{}", out.css);
        assert_eq!(
            declarations
                .iter()
                .map(|rule| {
                    rule.split(';')
                        .filter(|part| part.starts_with("--exact-said-"))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>(),
            [
                vec![
                    "--exact-said-width: ",
                    "--exact-said-height: ",
                    "--exact-said-max-height: ",
                    "--exact-said-padding-inline: ",
                    "--exact-said-padding-block: ",
                ],
                vec!["--exact-said-width: "],
                vec![],
            ],
            "{}",
            out.css,
        );
    }

    /// A rule's clear of a side clears the property its value would
    /// declare: a logical side's logical one, so right to left it clears
    /// the start side, as the kernel does, and a physical side's own. An
    /// empty value clears as `unset` does.
    #[test]
    fn a_clear_of_a_side_names_the_property_its_value_would() {
        for (sides, clear, cleared, other) in [
            (
                "padding-inline-start=16 padding-inline-end=8",
                "padding-inline-start",
                "padding-inline-start:unset;",
                "padding-left",
            ),
            (
                "padding-left=16",
                "padding-left",
                "padding-left:unset;",
                "padding-inline",
            ),
        ] {
            for value in ["unset", ""] {
                let plan = contract::compile(&format!(
                    "component App\n  view\n    column direction=\"rtl\" {sides}\n      @media (min-width: 900px)\n        {clear}=\"{value}\"\n      text \"a\"\n"
                ))
                .unwrap();
                let css = crate::emit::emit(&plan, false, false).unwrap().css;
                let media = &css[css.find("@media (min-width:900px)").expect(&css)..];
                assert!(media.contains(cleared), "{value:?}: {css}");
                assert!(!media.contains(other), "{value:?}: {css}");
            }
        }
    }

    /// A bare button's rule copies its inline padding, a clear included,
    /// where a checked menu's mark column adds to it (neutral.css), as its
    /// class does. A start the rule writes logically voids the copies of the
    /// class's physical sides, which the mark reads first.
    #[test]
    fn a_bare_buttons_rule_copies_its_padding_for_the_menu_mark() {
        // The custom properties `node`'s `@media` rule writes, joined.
        let copies = |node: &str, base: &str, rule: &str| {
            let plan = contract::compile(&format!(
                "component App\n  view\n    {node} {base}\n      @media (min-width: 700px)\n        {rule}\n      text \"Go\"\n"
            ))
            .unwrap();
            let css = crate::emit::emit(&plan, false, false).unwrap().css;
            let media = &css[css.find("@media (min-width:700px)").expect(&css)..];
            let declarations = media.split('}').next().unwrap().split(['{', ';']);
            let copied: Vec<_> = declarations
                .filter(|d| d.starts_with("--exact-padding-"))
                .collect();
            copied.join(" ")
        };
        let bare = "button appearance=\"none\"";
        let (start8, start40) = ("padding-inline-start=8", "padding-inline-start=40");
        let voided = "--exact-padding-left:initial --exact-padding-right:initial";
        let logical = format!("--exact-padding-inline-start:40px {voided}");
        assert_eq!(copies(bare, start8, start40), logical);
        assert_eq!(copies(bare, "padding=8", start40), logical);
        let cleared = format!("--exact-padding-inline-start:unset {voided}");
        assert_eq!(
            copies(bare, "padding=8", "padding-inline-start=\"\""),
            cleared
        );
        assert_eq!(copies(bare, "padding=8", "padding-inline-end=40"), "");
        let physical = copies(bare, "padding-left=8", "padding-left=40");
        assert_eq!(physical, "--exact-padding-left:40px");
        assert_eq!(copies("column", start8, start40), "");
    }

    /// The mark copies a rule's padding as the rule declares it, so a
    /// development build copies a token's `var()`, not its sentinel.
    #[test]
    fn the_marks_copy_of_a_rules_token_math_is_its_declaration() {
        let plan = contract::compile("theme\n  gutter = \"12px\"\n\ncomponent App\n  view\n    button appearance=\"none\" padding=8\n      @media (min-width: 700px)\n        padding-inline-start=\"calc(gutter * 2)\"\n      text \"Go\"\n").unwrap();
        for (dev, start) in [(false, "24px"), (true, "calc((var(--x-gutter)) * 2)")] {
            let css = crate::emit::emit(&plan, false, dev).unwrap().css;
            let media = &css[css.find("@media (min-width:700px)").expect(&css)..];
            let rule = media.split('}').next().unwrap();
            assert!(
                rule.contains(&format!("{{padding-inline-start:{start};")),
                "{css}"
            );
            let copy = format!(";--exact-padding-inline-start:{start};");
            assert!(rule.contains(&copy), "{css}");
        }
    }

    /// A rule that writes both physical sides, a clear included, leaves the
    /// mark nothing of an earlier rule's logical start.
    #[test]
    fn a_later_rules_physical_sides_void_an_earlier_logical_start() {
        // The mark's custom properties once every rule matches, the later
        // declaration of each winning.
        let marked = |rules: &str| {
            let plan = contract::compile(&format!(
                "component App\n  view\n    button appearance=\"none\" padding=8\n{rules}      text \"Go\"\n"
            ))
            .unwrap();
            let css = crate::emit::emit(&plan, false, false).unwrap().css;
            let mut held = std::collections::BTreeMap::new();
            for rule in css.split("@media ").skip(1) {
                let declarations = rule.splitn(3, '{').nth(2).unwrap().split('}').next();
                for d in declarations.unwrap().split(';') {
                    if let Some((name, value)) = d.split_once(':') {
                        if name.starts_with("--exact-padding-") {
                            held.insert(name.to_string(), value.to_string());
                        }
                    }
                }
            }
            held
        };
        let start = "      @media (min-width: 700px)\n        padding-inline-start=40\n";
        for clear in ["padding=\"unset\"", "padding=12"] {
            let later = format!("      @media (min-width: 800px)\n        {clear}\n");
            assert_eq!(
                marked(&format!("{start}{later}")),
                marked(&later),
                "{clear}"
            );
        }
    }

    /// A rule's last declaration of a side is the one it holds, a value or
    /// a clear, as CSS and the runner have it.
    #[test]
    fn a_rules_last_declaration_of_a_side_wins() {
        for (rows, held, gone) in [
            (
                "padding-inline-start=\"unset\"\n        padding=12",
                "padding-inline-start:12px;",
                "unset",
            ),
            (
                "padding=12\n        padding-inline-start=\"unset\"",
                "padding-inline-start:unset;",
                "padding-inline-start:12px",
            ),
            (
                "padding-left=\"unset\"\n        padding=12",
                "padding-left:12px;",
                "unset",
            ),
        ] {
            let plan = contract::compile(&format!(
                "component App\n  view\n    column direction=\"rtl\"\n      @media (min-width: 900px)\n        {rows}\n      text \"a\"\n"
            ))
            .unwrap();
            let css = crate::emit::emit(&plan, false, false).unwrap().css;
            let media = &css[css.find("@media (min-width:900px)").expect(&css)..];
            assert!(media.contains(held), "{rows}: {css}");
            assert!(!media.contains(gone), "{rows}: {css}");
        }
    }

    #[test]
    fn box_transform_and_media_overrides_emit_css_without_row_collision() {
        let plan = contract::compile(
            r#"component App
  view
    column
      box width=100 height=40 transform="skewX(-3deg) scaleY(106%)" transform-origin="50% 0"
      box width=100 height=40 transform="skewX(3grad) scaleY(106%)"
      box width=100 height=40 transform="skewX(5deg) translateX(1in)"
      box width=100 height=40 transform="skewX(10deg)"
        @media (min-width: 600px)
          transform="skewX(-3deg)"
      box width=100 height=40 transform="skewX(10deg)"
        @media (min-width: 600px)
          transform="none"
"#,
        )
        .unwrap();
        let out = crate::emit::emit(&plan, false, false).unwrap();
        let awning = exact_kernel::svg::TransformList::parse("skewX(-3deg) scaleY(1.06)")
            .unwrap()
            .css();
        let grad = exact_kernel::svg::TransformList::parse("skewX(2.7deg) scaleY(1.06)")
            .unwrap()
            .css();
        let inch = exact_kernel::svg::TransformList::parse("skewX(5deg) translateX(96px)")
            .unwrap()
            .css();
        assert!(
            out.css.contains(&format!("transform:{awning};")),
            "missing awning transform ({awning}): {}",
            out.css
        );
        assert!(
            out.css.contains(&format!("transform:{grad};")),
            "missing grad transform ({grad}): {}",
            out.css
        );
        assert!(
            out.css.contains(&format!("transform:{inch};")),
            "missing 1in transform ({inch}): {}",
            out.css
        );
        assert!(
            out.css.contains("transform:skewX(10deg);"),
            "base transform should stay on transform row: {}",
            out.css
        );
        assert!(
            out.css
                .contains("@media (min-width:600px){#exact-root#exact-root [data-exact-media=\"1\"]{transform:skewX(-3deg);}}"),
            "missing @media skewX: {}",
            out.css
        );
        assert!(
            out.css
                .contains("@media (min-width:600px){#exact-root#exact-root [data-exact-media=\"2\"]{transform:none;}}"),
            "missing @media none: {}",
            out.css
        );
    }

    #[test]
    fn media_control_size_clear_and_medium_project_custom_properties() {
        let plan = contract::compile(
            r#"component App
  view
    column
      select -exact-control-size="large"
        @media (min-width: 600px)
          -exact-control-size = "unset"
        option "One" value="a"
      button "Go" -exact-control-size="small"
        @media (min-width: 600px)
          -exact-control-size = "medium"
"#,
        )
        .unwrap();
        let out = crate::emit::emit(&plan, false, false).unwrap();
        let media = &out.css[out.css.find("@media (min-width:600px)").expect(&out.css)..];
        assert!(
            !media.contains("control-size:unset"),
            "control-size must project through custom properties: {media}"
        );
        assert!(
            media.contains("--exact-control-font-size:initial;--exact-touch-floor:initial;"),
            "unset must reset control-size custom properties to initial: {media}"
        );
        assert!(
            media.contains("--exact-control-font-size:1rem;--exact-touch-floor:initial;"),
            "medium must set 1rem and clear touch-floor: {media}"
        );
    }
}
