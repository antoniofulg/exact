//! @ref LLP 1139 D2, D6 (stage 12 C1) — a component's anatomy: each part a
//! node of its own view, named once and declared, its groups the table's,
//! the rows a class brings it in its groups (every branch, every state
//! layer), a native control's part the `control` group alone. Every
//! component here is written through [`spell`], r6's spelling (LLP 1139 §9
//! Q7 is open): a change of spelling changes that one function.

use crate::scratch::Scratch;
use contract::CompileError;
use std::path::Path;

/// A component in r6's spelling: a `parts` section of `name: groups` lines
/// before its view, and `part="name"` written by the view itself.
fn spell(head: &str, parts: &[(&str, &str)], view: &str) -> String {
    let mut s = format!("component App\n{head}");
    if !parts.is_empty() {
        s += "  parts\n";
        for (name, groups) in parts {
            s += &format!("    {name}: {groups}\n");
        }
    }
    s + "  view\n" + view
}

fn errors(src: &str) -> Vec<CompileError> {
    match contract::compile_path_source_all(Path::new("app.contract"), src, false) {
        Ok(_) => Vec::new(),
        Err(all) => all,
    }
}

/// The refusals of `src` with `id`, each `(line, message)`.
fn with(src: &str, id: &str) -> Vec<(u32, String)> {
    errors(src)
        .into_iter()
        .filter(|e| e.id == id)
        .map(|e| (e.span.line, e.message))
        .collect()
}

const STYLES: &str = "style Plain\n  background-color = \"#ffffff\"\n  border-top-left-radius = \"8px\"\n\nstyle Quiet\n  background-color = \"#eeeeee\"\n  box-shadow = \"none\"\n\nstyle Header\n  color = \"#111111\"\n  font-size = \"17px\"\n\n";

#[test]
fn a_component_with_parts_compiles_and_part_reaches_no_plan() {
    let src = STYLES.to_string()
        + &spell(
            "  state quiet = false\n",
            &[("surface", "paint shape space"), ("header", "text space")],
            "    column part=\"surface\" class=(quiet ? Quiet : Plain) padding=\"12px\"\n      text \"Title\" part=\"header\" class=Header\n",
        );
    let all = errors(&src);
    assert!(all.is_empty(), "{all:?}");
    let plan = contract::compile_path_source_all(Path::new("app.contract"), &src, false)
        .unwrap()
        .0;
    assert!(
        !plan.strings.iter().any(|s| s == "surface" || s == "header"),
        "a part's name reaches no plan"
    );
}

#[test]
fn a_part_is_one_declared_node_of_the_components_own_view() {
    let id = "lower-anatomy-part";
    // An entry with no node.
    let src = spell(
        "",
        &[("surface", "paint"), ("body", "space")],
        "    column part=\"surface\"\n      text \"a\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter()
            .any(|(l, m)| *l == 4 && m.contains("part `body`") && m.contains("names no node")),
        "{got:?}"
    );
    // A node with no entry.
    let src = spell(
        "",
        &[("surface", "paint")],
        "    column part=\"surface\"\n      text \"a\" part=\"title\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter()
            .any(|(l, m)| *l == 6 && m.contains("declares no part `title`")),
        "{got:?}"
    );
    // Two nodes, one part.
    let src = spell(
        "",
        &[("surface", "paint")],
        "    column part=\"surface\"\n      column part=\"surface\"\n        text \"a\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(|(l, m)| *l == 6 && m.contains("two nodes")),
        "{got:?}"
    );
    // A name by a computed value, and a name that is no lower-case word.
    let src = spell(
        "  state p = \"surface\"\n",
        &[("Surface", "paint")],
        "    column part=p\n      text \"a\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(|(_, m)| m.contains("string literal")),
        "{got:?}"
    );
    assert!(
        got.iter().any(|(_, m)| m.contains("lower-case word")),
        "{got:?}"
    );
    // A node of a used component's slot fill is that component's content.
    let src = spell(
        "",
        &[("inner", "paint")],
        "    Box()\n      text \"a\" part=\"inner\"\n",
    ) + "\ncomponent Box\n  slot\n  view\n    column\n      children\n";
    let got = with(&src, id);
    assert!(got.iter().any(|(_, m)| m.contains("slot fill")), "{got:?}");
}

#[test]
fn a_group_is_one_the_table_names() {
    let src = spell(
        "",
        &[("surface", "paint colour")],
        "    column part=\"surface\"\n      text \"a\"\n",
    );
    let got = with(&src, "lower-anatomy-group");
    assert!(
        got.iter()
            .any(|(l, m)| *l == 3 && m.contains("`colour` is no row group")),
        "{got:?}"
    );
}

#[test]
fn a_class_brings_a_part_only_its_groups_rows() {
    let id = "lower-anatomy-row";
    // Plain: Header's colour and size on a `space` part.
    let src = STYLES.to_string()
        + &spell(
            "",
            &[("body", "space")],
            "    column part=\"body\" class=Header\n      text \"a\"\n",
        );
    let got = with(&src, id);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got.iter().all(|(_, m)| m.contains("`style Header`")
            && m.contains("part `body`")
            && m.contains("takes `space`")),
        "{got:?}"
    );
    // Every branch of a choice: Quiet's shadow is paint, Plain's corner is not.
    let src = STYLES.to_string()
        + &spell(
            "  state q = false\n",
            &[("surface", "paint")],
            "    column part=\"surface\" class=(q ? Quiet : Plain)\n      text \"a\"\n",
        );
    let got = with(&src, id);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].1.contains("border-top-left-radius") && got[0].1.contains("`style Plain`"),
        "{got:?}"
    );
    // A state layer's row is its row's: `:disabled color` is text.
    let src = "style Dim\n  :disabled\n    color = \"#888888\"\n\n".to_string()
        + &spell(
            "",
            &[("surface", "paint")],
            "    button part=\"surface\" class=Dim appearance=\"none\"\n      text \"a\"\n",
        );
    let got = with(&src, id);
    assert!(
        got.iter()
            .any(|(_, m)| m.contains("color") && m.contains("`style Dim`")),
        "{got:?}"
    );
    // A shorthand's longhands, each: `padding` is space, `border` is not all paint.
    let src = "style Pad\n  padding = \"8px\"\n  border = \"1px solid #000000\"\n\n".to_string()
        + &spell(
            "",
            &[("surface", "space paint")],
            "    column part=\"surface\" class=Pad\n      text \"a\"\n",
        );
    let got = with(&src, id);
    assert!(
        !got.is_empty() && got.iter().all(|(_, m)| m.contains("`border`")),
        "{got:?}"
    );
    // The node's own rows are its own: no group limits them.
    let src = spell(
        "",
        &[("surface", "space")],
        "    column part=\"surface\" background-color=\"#ff0000\"\n      text \"a\"\n",
    );
    assert!(with(&src, id).is_empty());
}

/// The `text` group is the part's type: its OpenType features too
/// (`font-variant-numeric`, `font-variant-ligatures`, `font-feature-settings`).
#[test]
fn a_text_part_takes_the_faces_features() {
    let src = "style Figures\n  font-variant-numeric = \"tabular-nums\"\n  font-variant-ligatures = \"none\"\n  font-feature-settings = \"'cv05', 'zero'\"\n\n".to_string()
        + &spell(
            "",
            &[("label", "text")],
            "    column\n      text \"Il1 0\" part=\"label\" class=Figures\n",
        );
    let got = with(&src, "lower-anatomy-row");
    assert!(got.is_empty(), "{got:?}");
    assert!(errors(&src).is_empty(), "{:?}", errors(&src));
}

#[test]
fn a_native_controls_part_is_the_control_group_alone() {
    let id = "lower-anatomy-control";
    // `control` on what draws no native control.
    let src = spell(
        "",
        &[("surface", "control")],
        "    column part=\"surface\"\n      text \"a\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(|(_, m)| m.contains("no native control")),
        "{got:?}"
    );
    // A native control's part with another group.
    let src = spell(
        "  state on = false\n",
        &[("toggle", "control paint")],
        "    input type=\"checkbox\" switch checked=on aria-label=\"On\" part=\"toggle\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(|(_, m)| m.contains("`control` group alone")),
        "{got:?}"
    );
    // Its rows, its own or its classes': `accent-color` and `-exact-control-size` on a single-line input.
    let src = "style Tinted\n  accent-color = \"#0a7aff\"\n  background-color = \"#ffffff\"\n\n".to_string()
        + &spell("  state on = false\n", &[("toggle", "control")], "    input type=\"checkbox\" switch checked=on aria-label=\"On\" part=\"toggle\" class=Tinted\n");
    let got = with(&src, id);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].1.contains("background-color"), "{got:?}");
    // A native button: its native rows pass; a corner needs `appearance="auto"`.
    let src = spell(
        "",
        &[("go", "control")],
        "    button \"Go\" part=\"go\" font-weight=\"600\" border-top-left-radius=\"8px\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(
            |(_, m)| m.contains("appearance=\\\"auto\\\"") || m.contains("appearance=\"auto\"")
        ),
        "{got:?}"
    );
    let src = spell("", &[("go", "control")], "    button \"Go\" part=\"go\" font-weight=\"600\" border-top-left-radius=\"8px\" appearance=\"auto\"\n");
    assert!(with(&src, id).is_empty(), "{:?}", with(&src, id));
    // `:active background-color` checks the authored property on a `control` part, not `PressBackgroundColor`.
    let src = spell(
        "",
        &[("go", "control")],
        "    button \"Go\" part=\"go\"\n      :active\n        background-color=\"#aabbcc\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(|(_, m)| m.contains("background-color")),
        "{got:?}"
    );
    // On an authored pressable, a class's `:active` rows follow their authored groups.
    let src = "style Press\n  :active\n    background-color=\"#aabbcc\"\n\n".to_string()
        + &spell(
            "",
            &[("face", "paint")],
            "    button \"Go\" part=\"face\" appearance=\"none\" class=Press\n",
        );
    assert!(with(&src, "lower-anatomy-row").is_empty());
    let src = "style PressInk\n  :active\n    color=\"#aabbcc\"\n\n".to_string()
        + &spell(
            "",
            &[("face", "paint")],
            "    button \"Go\" part=\"face\" appearance=\"none\" class=PressInk\n",
        );
    assert!(
        with(&src, "lower-anatomy-row")
            .iter()
            .any(|(_, m)| m.contains("color")),
        "{:?}",
        with(&src, "lower-anatomy-row")
    );
}

#[test]
fn control_parts_admit_control_size_on_select_and_input_only() {
    let id = "lower-anatomy-control";
    // Issue #3641 repro: SelectRow and InputRow with `-exact-control-size` on `part="control"`,
    // directly, via class, conditional class, and bound prop, alongside `accent-color`.
    let src = "\
style Compact
  -exact-control-size = \"small\"
  accent-color = \"#0a7aff\"

style Regular
  -exact-control-size = \"medium\"

component App
  state picked = \"a\"
  state query = \"\"
  state dense = true
  action pick(v: string)
    picked = v
  action edit(v: string)
    query = v
  view
    column
      SelectRow(id=\"pick\", title=\"Theme\", value=picked, size=\"small\", dense=dense, change=pick)
        option \"A\" value=\"a\"
        option \"B\" value=\"b\"
      InputRow(title=\"Search\", value=query, dense=dense, input=edit)

component SelectRow
  props
    id: string
    title: string
    value: string
    size: enum<\"mini\", \"small\", \"medium\", \"large\">
    dense: bool
    change: action
  slot
  parts
    control: control
  view
    row align-items=\"center\" justify-content=\"space-between\" gap=\"12px\"
      text title font-size=\"0.875rem\" font-weight=500
      select part=\"control\" testId=id value=value change=change aria-label=title -exact-control-size=size
        children

component InputRow
  props
    title: string
    value: string
    dense: bool
    input: action
  parts
    control: control
  view
    row
      text title
      input part=\"control\" value=value input=input aria-label=title class=(dense ? Compact : Regular)
";
    assert!(errors(src).is_empty(), "{:?}", errors(src));

    // All single-line input types admit `-exact-control-size` in `part="control"`.
    for input_el in [
        "input type=\"text\" value=\"a\" aria-label=\"t\" part=\"c\" -exact-control-size=\"mini\"",
        "input type=\"search\" value=\"a\" aria-label=\"s\" part=\"c\" -exact-control-size=\"small\"",
        "input type=\"date\" value=\"2026-01-01\" aria-label=\"d\" part=\"c\" -exact-control-size=\"medium\"",
        "input type=\"checkbox\" checked=false aria-label=\"cb\" part=\"c\" -exact-control-size=\"small\"",
        "input type=\"checkbox\" switch checked=false aria-label=\"sw\" part=\"c\" -exact-control-size=\"large\"",
        "input type=\"range\" value=50 min=0 max=100 aria-label=\"r\" part=\"c\" -exact-control-size=\"small\"",
        "input type=\"color\" value=\"#000000\" aria-label=\"col\" part=\"c\" -exact-control-size=\"small\"",
    ] {
        let src = spell("", &[("c", "control")], &format!("    {input_el}\n"));
        assert!(errors(&src).is_empty(), "{input_el}: {:?}", errors(&src));
    }

    // `font-size` and `line-height` stay refused on `part="control"` for `select` and `input`.
    for (el, bad) in [
        (
            "select part=\"c\" value=\"a\" aria-label=\"Pick\" font-size=\"0.875rem\"\n      option \"A\" value=\"a\"",
            "font-size",
        ),
        (
            "input part=\"c\" value=\"a\" aria-label=\"Name\" font-size=\"0.875rem\"",
            "font-size",
        ),
        (
            "input part=\"c\" value=\"a\" aria-label=\"Name\" line-height=\"1.2\"",
            "line-height",
        ),
    ] {
        let src = spell("", &[("c", "control")], &format!("    {el}\n"));
        let got = with(&src, id);
        assert_eq!(got.len(), 1, "{el}: {got:?}");
        assert!(
            got[0].1.contains(bad) && got[0].1.contains("-exact-control-size"),
            "{el}: {got:?}"
        );
    }

    // `textarea`, `progress`, and unsupported `input` types (e.g. `week`) still refuse
    // `-exact-control-size` on `part="control"`, even when given a segmented `role`.
    for el in [
        "textarea part=\"c\" value=\"a\" aria-label=\"Notes\" -exact-control-size=\"small\"",
        "textarea part=\"c\" value=\"a\" aria-label=\"Notes\" class=Compact",
        "textarea part=\"c\" role=\"tablist\" value=\"a\" aria-label=\"Notes\" -exact-control-size=\"small\"",
        "textarea part=\"c\" role=\"radiogroup\" value=\"a\" aria-label=\"Notes\" -exact-control-size=\"small\"",
        "progress part=\"c\" aria-label=\"Loading\" -exact-control-size=\"small\"",
        "progress part=\"c\" role=\"tablist\" aria-label=\"Loading\" -exact-control-size=\"small\"",
        "input type=\"week\" part=\"c\" aria-label=\"Week\" -exact-control-size=\"small\"",
        "input type=\"week\" part=\"c\" role=\"tablist\" aria-label=\"Week\" -exact-control-size=\"small\"",
    ] {
        let src = "style Compact\n  -exact-control-size = \"small\"\n\n".to_string()
            + &spell("", &[("c", "control")], &format!("    {el}\n"));
        let got = with(&src, id);
        assert!(
            got.iter()
                .any(|(_, m)| m.contains("-exact-control-size")
                    && m.contains("`accent-color` alone")),
            "{el}: {got:?}"
        );
    }

    // Prop-driven `input type=kind` on `part="control"` defers eligibility until
    // instance lowering substitutes `kind`: supported kinds compile, unsupported refuse.
    let prop_field = "\
style Compact
  -exact-control-size = \"small\"

component App
  state q = \"\"
  state secret = true
  action edit(v: string)
    q = v
  view
    column
      Field(kind=\"search\", value=q, input=edit)
      KindField(kind=\"checkbox\")
      KindField(kind=\"color\")
      SecretField(kind=\"password\", secret=secret, value=q, input=edit)

component Field
  props
    kind: string
    value: string
    input: action
  parts
    control: control
  view
    input part=\"control\" type=kind value=value input=input aria-label=\"Field\" -exact-control-size=\"small\"

component KindField
  props
    kind: string
  parts
    control: control
  view
    input part=\"control\" type=kind aria-label=\"Kind\" -exact-control-size=\"small\"

component SecretField
  props
    kind: string
    secret: bool
    value: string
    input: action
  parts
    control: control
  view
    input part=\"control\" type=(secret ? kind : \"text\") value=value input=input aria-label=\"Secret\" class=Compact
";
    assert!(errors(prop_field).is_empty(), "{:?}", errors(prop_field));

    for bad_field in [
        "\
component App
  view
    Field(kind=\"week\")

component Field
  props
    kind: string
  parts
    control: control
  view
    input part=\"control\" type=kind aria-label=\"Week\" -exact-control-size=\"small\"
",
        "\
style Compact
  -exact-control-size = \"small\"

component App
  view
    Field(kind=\"week\")

component Field
  props
    kind: string
  parts
    control: control
  view
    input part=\"control\" type=kind aria-label=\"Week\" class=Compact
",
        "\
component App
  view
    Field(kind=\"week\")

component Field
  props
    kind: string
  parts
    control: control
  view
    input part=\"control\" type=kind aria-label=\"Week\"
      @media (min-width: 600px)
        -exact-control-size = \"small\"
",
    ] {
        let got = with(bad_field, id);
        assert!(
            got.iter()
                .any(|(_, m)| m.contains("-exact-control-size")
                    && m.contains("`accent-color` alone")),
            "{bad_field}: {got:?}"
        );
    }
}

/// LLP 1139 D5: the Forma IR file's `library` block, each component that
/// names parts with its parts (groups, and the slot's holder) and its
/// variant props (an enum or bool a class condition or a row's `?:` reads).
#[test]
fn the_ir_lists_parts_slot_and_variants() {
    let dir = Scratch::new(format!("exact2-anatomy-ir-{}", std::process::id()));
    let card = STYLES.to_string()
        + "component Card\n  props\n    tone: enum<\"plain\", \"quiet\">\n    dense: bool\n    title: string\n  slot\n  parts\n    surface: paint shape space\n    body: space\n  view\n    column part=\"surface\" class=(tone == \"quiet\" ? Quiet : Plain)\n      text title\n      column part=\"body\" gap=(dense ? \"4px\" : \"8px\")\n        children\n";
    std::fs::write(
        dir.join("app.contract"),
        "use Card from \"./card.contract\"\n\ncomponent App\n  view\n    Card(tone=\"plain\", dense=false, title=\"T\")\n      text \"a\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("card.contract"), card).unwrap();
    let app = contract::forma_params::params_of(&dir.join("app.contract"));
    let ir = contract::forma_params::library(&app, None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        ir,
        serde_json::json!([{
            "identity": "card.contract#Card",
            "name": "Card",
            "parts": [
                {"name": "surface", "groups": ["paint", "shape", "space"], "slot": false},
                {"name": "body", "groups": ["space"], "slot": true},
            ],
            "variants": [
                {"prop": "tone", "options": ["plain", "quiet"]},
                {"prop": "dense", "options": ["false", "true"]},
            ],
            // No library's (C2, LLP 1139 D0): no slot chain recorded.
            "library": false,
            "chain": [],
        }]),
        "{ir}"
    );
}

/// Round 1 (Astra, Grok): a native button's `control` part is refused
/// wherever lowering would demote the button to a bare box, by a row's
/// value too; a class row the node sets itself never reaches it; a node is
/// one part; and an anatomy refusal is said beside an unrelated type error.
#[test]
fn round_1_edges() {
    let id = "lower-anatomy-control";
    for (name, rows) in [
        ("stretch", "align-items=\"stretch\""),
        ("block", "display=\"block\""),
    ] {
        let src = spell(
            "",
            &[("go", "control")],
            &format!("    button \"Go\" part=\"go\" {rows}\n"),
        );
        let got = with(&src, id);
        assert!(
            got.iter().any(|(_, m)| m.contains("bare box")),
            "{name}: {got:?} / {:?}",
            errors(&src)
        );
    }
    // A class row the node overrides doesn't reach the part.
    let src = "style Wide\n  background-color = \"#ffffff\"\n  width = \"80px\"\n\n".to_string()
        + &spell(
            "",
            &[("surface", "paint")],
            "    column part=\"surface\" class=Wide width=\"100px\"\n      text \"a\"\n",
        );
    let got = with(&src, "lower-anatomy-row");
    assert!(got.is_empty(), "{got:?}");
    // Two names on one node: refused (the parser's duplicate attribute,
    // before the anatomy's own "a node is one part").
    let src = spell(
        "",
        &[("a", "paint"), ("b", "paint")],
        "    column part=\"a\" part=\"b\"\n      text \"x\"\n",
    );
    let all = errors(&src);
    assert!(
        all.iter().any(|e| e.id == "syntax-duplicate-attr"),
        "{all:?}"
    );
    // Beside a type error, the anatomy's own refusal is said too.
    let src = spell(
        "  state p = \"x\"\n",
        &[("surface", "paint")],
        "    column part=p disabled=missing\n      text \"a\"\n",
    );
    let all = errors(&src);
    assert!(all.iter().any(|e| e.id == "lower-anatomy-part"), "{all:?}");
    // The formatter keeps a part's `=` tight.
    let src = spell(
        "",
        &[("surface", "paint")],
        "    column part=\"surface\" padding=\"4px\"\n      text \"a\"\n",
    );
    assert_eq!(contract_syntax::fmt::format(&src).unwrap(), src);
}

/// Round 1 (Astra, Grok): a variant is an enum or bool prop a `class` or a
/// style row's `?:` or `match` reads, anywhere in it (an arm too), not one
/// another attribute reads, nor a name a `for` binds over a prop's.
#[test]
fn variants_are_read_by_classes_and_rows() {
    let dir = Scratch::new(format!("exact2-anatomy-var-{}", std::process::id()));
    let card = "component Card\n  props\n    loud: bool\n    tone: enum<\"red\", \"blue\">\n    active: bool\n    items: string[]\n    dense: bool\n  parts\n    surface: paint\n  view\n    column part=\"surface\" aria-label=(loud ? \"a\" : \"b\") background-color=(active ? tone : \"blue\")\n      for dense in items key=dense\n        text dense padding=(dense == \"x\" ? \"1px\" : \"2px\")\n";
    std::fs::write(
        dir.join("app.contract"),
        "use Card from \"./card.contract\"\n\ncomponent App\n  view\n    Card(loud=false, tone=\"red\", active=false, items=[], dense=false)\n",
    )
    .unwrap();
    std::fs::write(dir.join("card.contract"), card).unwrap();
    let app = contract::forma_params::params_of(&dir.join("app.contract"));
    let ir = contract::forma_params::library(&app, None);
    let _ = std::fs::remove_dir_all(&dir);
    let props: Vec<&str> = ir[0]["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["prop"].as_str().unwrap())
        .collect();
    assert_eq!(props, ["tone", "active"], "{ir}");
}

/// Round 2 (Astra, Grok): a `control` button is judged where lowering
/// draws it, in its instance's context (inside a grouped `list` it is a
/// row, a bare box), and after the keyframes its animation names exist; a
/// name a `match` arm binds in a row is no variant.
#[test]
fn round_2_edges() {
    let id = "lower-anatomy-control";
    let src = spell(
        "",
        &[("go", "control")],
        "    list appearance=\"auto\"\n      section\n        button \"Go\" part=\"go\"\n",
    );
    let got = with(&src, id);
    assert!(
        got.iter().any(|(_, m)| m.contains("bare box")),
        "{:?}",
        errors(&src)
    );
    let src = "keyframes Fade\n  from opacity=0\n  to opacity=1\n\n".to_string()
        + &spell(
            "",
            &[("go", "control")],
            "    button \"Go\" part=\"go\" animation=\"Fade 200ms\"\n",
        );
    assert!(errors(&src).is_empty(), "{:?}", errors(&src));
}

#[test]
fn a_match_arms_binding_is_no_variant() {
    let dir = Scratch::new(format!("exact2-anatomy-var2-{}", std::process::id()));
    let card = "component Card\n  props\n    dense: bool\n    pick: option<string>\n  parts\n    surface: paint\n  view\n    column part=\"surface\" padding=(match pick { case some(dense) => dense, case none => \"1px\" })\n      text \"a\"\n";
    std::fs::write(
        dir.join("app.contract"),
        "use Card from \"./card.contract\"\n\ncomponent App\n  view\n    Card(dense=false, pick=none)\n",
    )
    .unwrap();
    std::fs::write(dir.join("card.contract"), card).unwrap();
    let app = contract::forma_params::params_of(&dir.join("app.contract"));
    let ir = contract::forma_params::library(&app, None);
    let _ = std::fs::remove_dir_all(&dir);
    let props: Vec<&str> = ir[0]["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["prop"].as_str().unwrap())
        .collect();
    assert!(!props.contains(&"dense"), "{ir}");
}

/// Round 3 (Astra): a node's shorthand overrides its class's longhands
/// (and the reverse) in the same layer; a button no group names `control`
/// and no `appearance="auto"` says native is the authored pressable, which
/// takes the paint groups.
#[test]
fn round_3_edges() {
    let src = "style Spaced\n  margin-top = \"8px\"\n  background-color = \"#ffffff\"\n\n"
        .to_string()
        + &spell(
            "",
            &[("surface", "paint")],
            "    column part=\"surface\" class=Spaced margin=\"0px\"\n      text \"a\"\n",
        );
    assert!(
        with(&src, "lower-anatomy-row").is_empty(),
        "{:?}",
        errors(&src)
    );
    let src = "style Post\n  background-color = \"#0a7aff\"\n  border-top-left-radius = \"8px\"\n\n"
        .to_string()
        + &spell(
            "",
            &[("post", "paint shape")],
            "    button \"Post\" part=\"post\" class=Post\n",
        );
    let all = errors(&src);
    assert!(
        !all.iter().any(|e| e.id.starts_with("lower-anatomy")),
        "{all:?}"
    );
}

/// Re-check after round 3 (Astra): a default button the platform draws as
/// its own, named for the paint groups, is refused where lowering decides
/// it; with `appearance="none"` it is the authored pressable.
#[test]
fn a_native_buttons_part_is_control_where_lowering_draws_it() {
    let src = spell(
        "",
        &[("face", "paint")],
        "    button \"Go\" part=\"face\"\n",
    );
    let got = with(&src, "lower-anatomy-control");
    assert!(
        got.iter().any(|(_, m)| m.contains("draws as its own")),
        "{:?}",
        errors(&src)
    );
    let src = spell(
        "",
        &[("face", "paint")],
        "    button \"Go\" part=\"face\" appearance=\"none\" background-color=\"#0a7aff\"\n",
    );
    assert!(
        with(&src, "lower-anatomy-control").is_empty(),
        "{:?}",
        errors(&src)
    );
}

/// LLP 1139 D5, for stage D's selection report (rt1): the source map names
/// the part each node is, since `part=` reaches no plan or host.
#[test]
fn the_source_map_names_a_nodes_part() {
    let src = STYLES.to_string()
        + &spell(
            "",
            &[("surface", "paint shape space"), ("header", "text space")],
            "    column part=\"surface\" padding=\"12px\"\n      text \"Title\" part=\"header\" class=Header\n      text \"plain\"\n",
        );
    let (plan, map) =
        contract::compile_path_source_mapped(Path::new("app.contract"), &src).unwrap();
    let json: serde_json::Value = serde_json::from_str(&map.json(&plan.encode())).unwrap();
    let parts: Vec<Option<&str>> = json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["part"].as_str())
        .collect();
    assert!(
        parts.contains(&Some("surface")) && parts.contains(&Some("header")),
        "{parts:?}"
    );
    assert!(parts.contains(&None), "{parts:?}");
}
