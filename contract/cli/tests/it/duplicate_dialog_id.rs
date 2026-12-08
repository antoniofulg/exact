//! LLP 1021, "One dialog per `id`" (#3364): literal `dialog` `id`s that the
//! expanded view shows can be mounted twice at once are refused at build
//! (`lower-duplicate-id`).

fn compile_err(source: &str) -> contract::CompileError {
    contract::compile(source).expect_err("expected compilation to fail")
}

#[test]
fn refuses_two_non_exclusive_literal_dialogs_naming_both() {
    let source = r#"component App
  view
    column
      dialog id="edit"
        text "First"
      dialog id="edit"
        text "Second"
"#;
    let err = compile_err(source);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(err.message.contains("line 4"), "{}", err.message);
    assert!(err.message.contains("line 6"), "{}", err.message);
    assert!(err.message.contains("showModal"), "{}", err.message);

    // Separate `if` blocks are not exclusive arms of one choice.
    let separate_ifs = r#"component App
  state a = true
  state b = true
  view
    column
      if a
        dialog id="edit"
          text "A"
      if b
        dialog id="edit"
          text "B"
"#;
    let err = compile_err(separate_ifs);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("line 7"), "{}", err.message);
    assert!(err.message.contains("line 10"), "{}", err.message);

    // Empty literal `id=""` collides on hosts that compare `id` strings directly.
    let empty_siblings = r#"component App
  action open
    showModal("")
  view
    column
      dialog id=""
        text "First"
      dialog id=""
        text "Second"
"#;
    let err = compile_err(empty_siblings);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"\"`"), "{}", err.message);
    assert!(err.message.contains("line 6"), "{}", err.message);
    assert!(err.message.contains("line 8"), "{}", err.message);

    let empty_under_for = r#"component App
  state items = [1, 2]
  view
    column
      for item in items key=item
        dialog id=""
          text "Row"
"#;
    let err = compile_err(empty_under_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"\"`"), "{}", err.message);
    assert!(err.message.contains("`for` at line 5"), "{}", err.message);
}

#[test]
fn refuses_literal_dialog_under_for_naming_the_for() {
    let source = r#"component App
  state items = [1, 2]
  view
    column
      for item in items key=item
        dialog id="edit"
          text "Edit"
"#;
    let err = compile_err(source);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(err.message.contains("line 6"), "{}", err.message);
    assert!(err.message.contains("`for` at line 5"), "{}", err.message);
    assert!(err.message.contains("showModal"), "{}", err.message);
}

#[test]
fn refuses_component_expanded_literal_dialog_used_twice_or_under_for() {
    // Component with hardcoded literal dialog id used twice (issue #3364 shape).
    let twice = r#"component App
  view
    column
      Editor()
      Editor()

component Editor
  view
    column
      dialog id="edit"
        text "Editing"
"#;
    let err = compile_err(twice);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(
        err.message.contains("`Editor` used at line 4"),
        "{}",
        err.message
    );
    assert!(
        err.message.contains("`Editor` used at line 5"),
        "{}",
        err.message
    );

    // Component taking `id` prop called twice with the same literal string.
    let prop_twice = r#"component App
  view
    column
      Editor(id="edit")
      Editor(id="edit")

component Editor
  props
    id: string
  view
    column
      dialog id=id
        text "Editing"
"#;
    let err = compile_err(prop_twice);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 5);
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(
        err.message.contains("`Editor` used at line 4"),
        "{}",
        err.message
    );
    assert!(
        err.message.contains("`Editor` used at line 5"),
        "{}",
        err.message
    );

    // Component taking an `enum<...>` `id` prop wraps the literal in `Expr::Typed`.
    let enum_prop_twice = r#"component App
  view
    column
      Editor(id="edit")
      Editor(id="edit")

component Editor
  props
    id: enum<"edit", "save">
  view
    column
      dialog id=id
        text "Editing"
"#;
    let err = compile_err(enum_prop_twice);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 5);
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(
        err.message.contains("`Editor` used at line 4"),
        "{}",
        err.message
    );
    assert!(
        err.message.contains("`Editor` used at line 5"),
        "{}",
        err.message
    );

    let enum_prop_under_for = r#"component App
  state items = [1, 2]
  view
    column
      for item in items key=item
        Editor(id="edit")

component Editor
  props
    id: enum<"edit", "save">
  view
    column
      dialog id=id
        text "Editing"
"#;
    let err = compile_err(enum_prop_under_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(
        err.message.contains("`Editor` used at line 6"),
        "{}",
        err.message
    );
    assert!(err.message.contains("`for` at line 5"), "{}", err.message);

    // Component holding a literal dialog id used inside a `for` (such as a tab stack).
    let under_for = r#"component App
  state stack = [1, 2]
  view
    column
      for entry in stack key=entry
        Editor()

component Editor
  view
    column
      dialog id="edit"
        text "Editing"
"#;
    let err = compile_err(under_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(
        err.message.contains("`Editor` used at line 6"),
        "{}",
        err.message
    );
    assert!(err.message.contains("`for` at line 5"), "{}", err.message);
}

#[test]
fn refuses_constant_template_dialog_ids() {
    // Plain backtick template under `for` folds to the literal string.
    let plain_under_for = r#"component App
  state items = [1, 2]
  view
    column
      for item in items key=item
        dialog id=`edit`
          text "Edit"
"#;
    let err = compile_err(plain_under_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(err.message.contains("`for` at line 5"), "{}", err.message);

    // Constant arithmetic interpolation and empty template both fold under `for`.
    let arithmetic = r#"component App
  state items = [1, 2]
  view
    column
      for item in items key=item
        dialog id=`edit-${1 + 1}`
          text "Edit"
"#;
    let err = compile_err(arithmetic);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"edit-2\"`"), "{}", err.message);
    assert!(err.message.contains("`for` at line 5"), "{}", err.message);

    let empty_tpl = r#"component App
  state items = [1, 2]
  view
    column
      for item in items key=item
        dialog id=``
          text "Empty"
"#;
    let err = compile_err(empty_tpl);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"\"`"), "{}", err.message);

    // Constant template collides with an identical quoted literal id.
    let mixed = r#"component App
  view
    column
      dialog id="edit"
        text "Quoted"
      dialog id=`edit`
        text "Template"
"#;
    let err = compile_err(mixed);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(err.message.contains("line 4"), "{}", err.message);
    assert!(err.message.contains("line 6"), "{}", err.message);

    // Constant template passed through a component `string` prop and an `enum<...>` prop in a
    // template hole both fold to the literal string.
    let prop_tpl = r#"component App
  state items = ["a", "b"]
  view
    column
      for item in items key=item
        Editor(id=`edit`)

component Editor
  props
    id: string
  view
    dialog id=id
      text "Edit"
"#;
    let err = compile_err(prop_tpl);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);

    let enum_hole_tpl = r#"component App
  state items = ["a", "b"]
  view
    column
      for item in items key=item
        Editor(kind="edit")

component Editor
  props
    kind: enum<"edit", "save">
  view
    dialog id=`dialog-${kind}`
      text "Edit"
"#;
    let err = compile_err(enum_hole_tpl);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(
        err.message.contains("`id=\"dialog-edit\"`"),
        "{}",
        err.message
    );

    let const_branch_in_for = r#"component App
  state items = ["a", "b"]
  view
    column
      for item in items key=item
        dialog id=`edit-${true ? "x" : item}`
          text "Edit"
"#;
    let err = compile_err(const_branch_in_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"edit-x\"`"), "{}", err.message);

    // Constant boolean template holes (direct, negated, and via `bool` prop) fold and are refused.
    let bool_under_for = r#"component App
  view
    column
      for x in [1, 2] key=x
        dialog id=`edit-${true}`
          text "Edit"
"#;
    let err = compile_err(bool_under_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 5);
    assert!(
        err.message.contains("`id=\"edit-true\"`"),
        "{}",
        err.message
    );
    assert!(err.message.contains("`for` at line 4"), "{}", err.message);

    let bool_expr_and_collision = r#"component App
  view
    column
      dialog id="edit-false"
        text "Quoted"
      dialog id=`edit-${not true}`
        text "Template"
"#;
    let err = compile_err(bool_expr_and_collision);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(
        err.message.contains("`id=\"edit-false\"`"),
        "{}",
        err.message
    );

    let bool_prop_under_for = r#"component App
  view
    column
      for x in [1, 2] key=x
        Editor(flag=true)

component Editor
  props
    flag: bool
  view
    dialog id=`edit-${flag}`
      text "Edit"
"#;
    let err = compile_err(bool_prop_under_for);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(
        err.message.contains("`id=\"edit-true\"`"),
        "{}",
        err.message
    );

    // Concatenated attribute templates fold just like attribute lowering does.
    let add_templates = r#"component App
  view
    column
      dialog id="edit"
        text "First"
      dialog id=(`ed` + `it`)
        text "Second"
"#;
    let err = compile_err(add_templates);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(err.message.contains("`id=\"edit\"`"), "{}", err.message);
    assert!(err.message.contains("line 4"), "{}", err.message);
    assert!(err.message.contains("line 6"), "{}", err.message);

    let add_bool_template = r#"component App
  view
    column
      dialog id="edit-true"
        text "First"
      dialog id=(`edit-` + `${true}`)
        text "Second"
"#;
    let err = compile_err(add_bool_template);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 6);
    assert!(
        err.message.contains("`id=\"edit-true\"`"),
        "{}",
        err.message
    );

    // A template prop read twice reaches the dialog under the `let` its instance shares it
    // through; the `let` does not hide the constant.
    for (arg, uses) in [
        (
            "`ed`",
            "      for i in [1, 2] key=i\n        Editor(x=ARG)\n",
        ),
        ("(`e` + `d`)", "      Editor(x=ARG)\n      Editor(x=ARG)\n"),
    ] {
        let shared = format!(
            "component App\n  view\n    column\n{}\ncomponent Editor\n  props\n    x: string\n  view\n    dialog id=`${{x}}-${{x}}`\n      text \"Edit\"\n",
            uses.replace("ARG", arg)
        );
        let err = compile_err(&shared);
        assert_eq!(err.id, "lower-duplicate-id", "{shared}");
        assert!(err.message.contains("`id=\"ed-ed\"`"), "{}", err.message);
    }

    // A template only in the `let`'s value counts too, as (`ed` + `ed`) written in place does.
    let shared_add = r#"component App
  view
    column
      for i in [1, 2] key=i
        Editor(x=`ed`)

component Editor
  props
    x: string
  view
    dialog id=(x + x)
      text "Edit"
"#;
    let err = compile_err(shared_add);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(err.message.contains("`id=\"eded\"`"), "{}", err.message);

    // The attribute folder evaluates each hole on its own budget; what it folds is known.
    let folded_holes = r#"component App
  view
    column
      for i in [1, 2] key=i
        dialog id=`${sum(range(22000))}-${sum(range(22000))}`
          text "Edit"
"#;
    let err = compile_err(folded_holes);
    assert_eq!(err.id, "lower-duplicate-id");
    assert!(
        err.message.contains("`id=\"241989000-241989000\"`"),
        "{}",
        err.message
    );
}

#[test]
fn accepts_exclusive_arms_computed_ids_single_dialog_and_non_dialogs() {
    for source in [
        // Single literal dialog at root, plus distinct literal dialog ids.
        r#"component App
  view
    column
      dialog id="edit"
        text "Edit"
      dialog id="delete"
        text "Delete"
"#,
        // Two arms of one `if` (including nested `if`/`else`).
        r#"component App
  state a = true
  state b = false
  view
    column
      if a
        if b
          dialog id="edit"
            text "AB"
        else
          dialog id="edit"
            text "A"
      else
        dialog id="edit"
          text "Other"
"#,
        // Two arms of one `match`.
        r#"component App
  state current: option<string> = none
  view
    column
      match current
        case some(name)
          dialog id="edit"
            text name
        case none
          dialog id="edit"
            text "Empty"
"#,
        // Computed template id under `for` (direct, concat, via component prop, a shared prop
        // read twice, and runtime boolean).
        r#"component App
  state items = ["a", "b"]
  state flag = true
  view
    column
      for x in items key=x
        dialog id=`inline-${x}`
          text x
        dialog id=(`concat-` + x)
          text x
        dialog id=`bool-${flag}`
          text "Flag"
        Editor(id=`edit-${x}`)
        Flagged(flag=flag)
        Shared(x=`row-${x}`)

component Editor
  props
    id: string
  view
    column
      dialog id=id
        text "Edit"

component Flagged
  props
    flag: bool
  view
    dialog id=`flagged-${flag}`
      text "Edit"

component Shared
  props
    x: string
  view
    dialog id=`${x}-${x}`
      text "Edit"
"#,
        // Same component used twice with distinct literal prop ids.
        r#"component App
  view
    column
      Editor(id="tab-a")
      Editor(id="tab-b")

component Editor
  props
    id: string
  view
    column
      dialog id=id
        text "Edit"
"#,
        // Computed ids at root are never refused.
        r#"component App
  state prefix = "edit"
  view
    column
      dialog id=prefix
        text "One"
      dialog id=prefix
        text "Two"
"#,
        // Repeated `popover` ids and non-dialog ids are untouched.
        r#"component App
  state items = [1, 2]
  view
    column
      box id="menu" popover="auto"
        text "One"
      box id="menu" popover="auto"
        text "Two"
      for x in items key=x
        box id="row-menu" popover="auto"
          text "Row"
        box id="row-box"
          text "Plain"
"#,
        // Dialogs without an id are untouched; a single literal `id=""` at root is accepted.
        r#"component App
  state items = [1, 2]
  view
    column
      for x in items key=x
        dialog
          text "Anonymous"
      dialog id=""
        text "Single empty"
"#,
        // Dead branch pruned before checking does not collide with live dialog.
        r#"component App
  view
    column
      if false
        dialog id="edit"
          text "Dead"
      dialog id="edit"
        text "Live"
"#,
    ] {
        contract::compile(source).unwrap_or_else(|e| panic!("unexpected refusal: {e}\n{source}"));
    }
}

#[test]
fn refuses_cross_file_component_once_per_dialog() {
    // Three uses of a dialog in another file make one refusal there, naming the first two uses;
    // the app's own duplicate keeps its refusal.
    let dir = crate::scratch::Scratch::new(format!("exact2-dup-dialog-id-{}", std::process::id()));
    std::fs::write(
        dir.join("editor.contract"),
        "component Editor\n  view\n    column\n      dialog id=\"edit\"\n        text \"Edit\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app.contract"),
        "use Editor from \"./editor.contract\"\ncomponent App\n  view\n    column\n      Editor()\n      Editor()\n      Editor()\n      dialog id=\"other\"\n      dialog id=\"other\"\n",
    )
    .unwrap();
    let errs = contract::compile_path_all(&dir.join("app.contract"), false)
        .err()
        .expect("expected duplicate dialog refusals");
    assert_eq!(errs.len(), 2, "{errs:?}");
    assert!(
        errs.iter().all(|e| e.id == "lower-duplicate-id"),
        "{errs:?}"
    );
    let in_file = |name: &str| {
        let e = errs
            .iter()
            .find(|e| e.file.as_ref().is_some_and(|f| f.ends_with(name)));
        e.unwrap_or_else(|| panic!("no refusal in {name}: {errs:?}"))
    };
    let edit = in_file("editor.contract");
    assert!(
        edit.message
            .contains("line 4 (via `Editor` used at app.contract:5) and")
            && edit
                .message
                .contains("line 4 (via `Editor` used at app.contract:6) are"),
        "{edit}"
    );
    let other = in_file("app.contract");
    assert_eq!(other.span.line, 9, "{other}");
}

#[test]
fn refuses_slot_rendering_children_twice_naming_each_mount() {
    let twice = "component Twice\n  slot\n  view\n    column\n      children\n      children\n";
    let fill =
        "component App\n  view\n    Twice()\n      dialog id=\"edit\"\n        text \"Edit\"\n";
    let cases = [
        // Sibling `children` in one slot component; lines 11 and 12 are its `children`.
        (
            format!("{fill}\n{twice}"),
            [
                "line 4 (via `children` at line 11, `Twice` used at line 3) and",
                "line 4 (via `children` at line 12, `Twice` used at line 3) are",
            ],
        ),
        // Bare `children` with no element around them.
        (
            format!("{fill}\ncomponent Twice\n  slot\n  view\n    children\n    children\n"),
            [
                "line 4 (via `children` at line 10, `Twice` used at line 3) and",
                "line 4 (via `children` at line 11, `Twice` used at line 3) are",
            ],
        ),
        // A wrapped and a bare `children`.
        (
            format!("{fill}\ncomponent Twice\n  slot\n  view\n    box\n      children\n    children\n"),
            [
                "line 4 (via `children` at line 11, `Twice` used at line 3) and",
                "line 4 (via `children` at line 12, `Twice` used at line 3) are",
            ],
        ),
        // `children` forwarded into an inner slot that renders it twice.
        (
            format!(
                "{fill}\ncomponent Outer\n  slot\n  view\n    Inner()\n      children\n\ncomponent Inner\n  slot\n  view\n    column\n      children\n      children\n"
            )
            .replace("Twice()", "Outer()"),
            [
                "line 4 (via `children` at line 11, `children` at line 17, `Inner` used at line 10, `Outer` used at line 3) and",
                "line 4 (via `children` at line 11, `children` at line 18, `Inner` used at line 10, `Outer` used at line 3) are",
            ],
        ),
        // Forwarded to sibling `Left()` and `Right()` wrappers.
        (
            format!(
                "{fill}\ncomponent Twice\n  slot\n  view\n    column\n      Left()\n        children\n      Right()\n        children\n\ncomponent Left\n  slot\n  view\n    children\n\ncomponent Right\n  slot\n  view\n    children\n"
            ),
            [
                "line 4 (via `children` at line 12, `children` at line 19, `Left` used at line 11, `Twice` used at line 3) and",
                "line 4 (via `children` at line 14, `children` at line 24, `Right` used at line 13, `Twice` used at line 3) are",
            ],
        ),
        // An innocent slot (`Card`) inside the one that duplicates.
        (
            format!(
                "component App\n  view\n    Twice()\n      Card()\n        dialog id=\"edit\"\n          text \"Edit\"\n\n{twice}\ncomponent Card\n  slot\n  view\n    children\n"
            ),
            [
                "line 5 (via `children` at line 18, `Card` used at line 4, `children` at line 12, `Twice` used at line 3) and",
                "line 5 (via `children` at line 18, `Card` used at line 4, `children` at line 13, `Twice` used at line 3) are",
            ],
        ),
        // A component use as the fill, through a wrapped and a bare `children`.
        (
            "component App\n  view\n    Twice()\n      Editor()\n\ncomponent Twice\n  slot\n  view\n    box\n      children\n    children\n\ncomponent Editor\n  view\n    dialog id=\"edit\"\n      text \"Edit\"\n".into(),
            [
                "line 15 (via `Editor` used at line 4, `children` at line 10, `Twice` used at line 3) and",
                "line 15 (via `Editor` used at line 4, `children` at line 11, `Twice` used at line 3) are",
            ],
        ),
    ];
    for (source, places) in cases {
        let err = compile_err(&source);
        assert_eq!(err.id, "lower-duplicate-id", "{source}");
        for place in places {
            assert!(err.message.contains(place), "{source}\n{}", err.message);
        }
    }
}

#[test]
fn merges_deep_exclusive_arms_and_nested_or_swapped_collisions() {
    // Nested `dialog` inside `dialog` with the same literal id coexists and is refused.
    let nested_dialog = r#"component App
  view
    dialog id="edit"
      dialog id=`edit`
        text "Inner"
"#;
    let err = compile_err(nested_dialog);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 4);
    assert!(err.message.contains("line 3"), "{}", err.message);
    assert!(err.message.contains("line 4"), "{}", err.message);

    // Small-to-large merge keeps the earlier source place across both exclusive and coexisting merges.
    let earlier_witness = r#"component App
  state a = true
  view
    column
      if a
        dialog id="x"
          text "Arm0"
      else
        dialog id="x"
          text "Arm1"
        dialog id="y"
          text "Extra"
      dialog id="x"
        text "After"
"#;
    let err = compile_err(earlier_witness);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 13);
    assert!(err.message.contains("line 6"), "{}", err.message);
    assert!(err.message.contains("line 13"), "{}", err.message);

    let smaller_left = r#"component App
  state a = true
  view
    column
      dialog id="y"
        text "Before"
      if a
        dialog id="x"
          text "X"
        dialog id="y"
          text "Y"
        dialog id="z"
          text "Z"
      else
        dialog id="w"
          text "W"
"#;
    let err = compile_err(smaller_left);
    assert_eq!(err.id, "lower-duplicate-id");
    assert_eq!(err.span.line, 10);
    assert!(err.message.contains("line 5"), "{}", err.message);
    assert!(err.message.contains("line 10"), "{}", err.message);

    // Exclusive arms keep each of their sites, so one build names every dialog to change.
    let sibling_choices = r#"component App
  state a = true
  state b = true
  view
    column
      if a
        dialog id="edit"
          text "1"
      else
        dialog id="edit"
          text "2"
      if b
        dialog id="edit"
          text "3"
      else
        dialog id="edit"
          text "4"
"#;
    let repeated_choice = r#"component App
  view
    column
      Editor()
      Editor()

component Editor
  state editing = true
  view
    if editing
      dialog id="sheet"
        text "A"
    else
      dialog id="sheet"
        text "B"
"#;
    for (source, lines, other) in [
        (sibling_choices, [13, 16], ["line 7 and", "line 7 and"]),
        (
            repeated_choice,
            [11, 14],
            [
                "line 11 (via `Editor` used at line 4)",
                "line 14 (via `Editor` used at line 4)",
            ],
        ),
    ] {
        let path = std::path::Path::new("choices.contract");
        let errs = contract::compile_path_source_all(path, source, false)
            .err()
            .expect("collisions across choices must be refused");
        let refused: Vec<_> = errs.iter().map(|e| (e.id.as_str(), e.span.line)).collect();
        assert_eq!(refused, lines.map(|l| ("lower-duplicate-id", l)));
        for (err, other) in errs.iter().zip(other) {
            assert!(err.message.contains(other), "{}", err.message);
        }
    }

    // 10 nested binary choices produce 1,024 mutually exclusive sites with one shared literal id;
    // subtree merging checks it linearly rather than scanning all pairs quadratically.
    let mut deep =
        String::from("component App\n  state f = true\n  view\n    column\n      L0(f=f)\n");
    for i in 0..10 {
        let arm = if i + 1 < 10 {
            format!("      L{}(f=f)\n", i + 1)
        } else {
            "      dialog id=\"d\"\n        text \"Ok\"\n".into()
        };
        deep.push_str(&format!(
            "\ncomponent L{i}\n  props\n    f: bool\n  view\n    if f\n{arm}    else\n{arm}"
        ));
    }
    contract::compile(&deep).expect("mutually exclusive deep arms must compile cleanly");

    // 10 levels of duplicating components produce 1,024 coexisting copies of one dialog: they
    // make one refusal, so a dialog after them (`late`) still has its own.
    let mut coexisting =
        String::from("component App\n  view\n    column\n      L0()\n      Late()\n");
    for i in 0..10 {
        let use_next = format!("      L{}()\n", i + 1);
        coexisting.push_str(&format!(
            "\ncomponent L{i}\n  view\n    column\n{use_next}{use_next}"
        ));
    }
    coexisting.push_str("\ncomponent L10\n  view\n    dialog id=\"d\"\n\ncomponent Late\n  view\n    column\n      dialog id=\"late\"\n      dialog id=\"late\"\n");
    let errs = contract::compile_path_source_all(
        std::path::Path::new("coexisting.contract"),
        &coexisting,
        false,
    )
    .err()
    .expect("1,024 coexisting dialogs must be refused");
    let refused: Vec<_> = errs.iter().map(|e| (e.id.as_str(), e.span.line)).collect();
    assert_eq!(
        refused,
        [("lower-duplicate-id", 69), ("lower-duplicate-id", 75)]
    );
    assert!(errs[0].message.contains("`id=\"d\"`"), "{}", errs[0]);

    // More than `MAX_REFUSALS` distinct refusals show the first in source order, including an
    // earlier one (`early`) the walk reaches last.
    let mut many = String::from(
        "component App\n  view\n    column\n      Many()\n      dialog id=\"early\"\n      dialog id=\"early\"\n\ncomponent Many\n  view\n    column\n",
    );
    for i in 0..25 {
        many.push_str(&format!(
            "      dialog id=\"p{i}\"\n      dialog id=\"p{i}\"\n"
        ));
    }
    let errs =
        contract::compile_path_source_all(std::path::Path::new("many.contract"), &many, false)
            .err()
            .expect("25 duplicated ids must be refused");
    assert_eq!(errs.len(), contract_lower::MAX_REFUSALS);
    assert!(errs.iter().all(|e| e.id == "lower-duplicate-id"));
    assert!(errs[0].message.contains("`id=\"early\"`"), "{}", errs[0]);
    assert!(errs[19].message.contains("`id=\"p18\"`"), "{}", errs[19]);
}
