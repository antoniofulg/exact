//! @ref LLP 1115 §3, LLP 1115.000 D3.5 — default `LinkText` colour for links and runs.

use exact_kernel::StyleId;
use exact_plan::BindingsRow;

impl crate::Lowerer<'_> {
    /// @ref LLP 1115 §3, LLP 1115.000 D3.5 — a link's unsaid colour is the
    /// platform's link role (the tint on iOS, `linkColor` on macOS, the
    /// accent on the web), as the UA's `a:link` is: a run with an `href` in
    /// its paragraph, and a block `link` of text (a `tel:` or `mailto:`
    /// value, a "Learn more"), which a hand-built screen draws in the tint.
    /// A `link` holding a row or a column, or given a `role`, is its
    /// author's row or button and keeps inheriting. Pushed before the
    /// author's rows, so a `color` on the link, the run or a class wins. A
    /// terminal entry's block link is left as it is: what a terminal shows
    /// for a link is the terminal's to decide (`QUEUE.md`).
    ///
    /// An `href` that turns out empty is no link (`Props::link` is how a
    /// host reads the value), so the row follows the value: a computed
    /// `href` chooses between the role and `inherit` as it changes, and a
    /// written `href=""` gets no row. A package that writes `href=r.href`
    /// on every run of a paragraph, empty for plain prose, then colours
    /// only its links.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn link_color(
        &mut self,
        tag: &str,
        parent_tag: Option<&str>,
        attrs: &[contract_syntax::Attr],
        children: &[contract_syntax::Node],
        scope: &crate::Scope,
        locals: u16,
        bindings: &mut Vec<BindingsRow>,
    ) {
        use contract_syntax::Expr;
        let Some(chosen) = self.link_colour(tag, parent_tag, attrs, children) else {
            return;
        };
        let link = match &chosen {
            Expr::Str(word, _) if word == "LinkText" => self.fixed(true, "LinkText"),
            // A value the attribute's own lowering refuses is said there.
            _ => match self.expr_code(&chosen, scope, locals) {
                Ok(code) => code,
                Err(_) => return,
            },
        };
        bindings.push(crate::style_row(StyleId::TextColor, link, crate::IMPLIED));
    }

    /// The colour a link's text takes when its author writes none: `LinkText`,
    /// or `inherit` where its computed target is empty; `None` for a node that
    /// is no link's text (a state part's base, LLP 1121 D8, reads it too).
    pub(crate) fn link_colour(
        &self,
        tag: &str,
        parent_tag: Option<&str>,
        attrs: &[contract_syntax::Attr],
        children: &[contract_syntax::Node],
    ) -> Option<contract_syntax::Expr> {
        use contract_syntax::{BinOp, Expr, Node, TemplatePart};
        // Texts and images alone, an `if` or a `for` of them included.
        fn words(node: &Node) -> bool {
            match node {
                Node::Element { tag, .. } => crate::prose::phrasing(tag) || tag == "image",
                Node::Use { .. } | Node::Children { .. } => false,
                node => node.children().all(words),
            }
        }
        let has = |name: &str| attrs.iter().any(|a| a.name == name);
        let href = attrs.iter().rev().find(|a| a.name == "href");
        let run =
            tag == "text" && parent_tag.is_some_and(crate::prose::text_container) && href.is_some();
        let block = tag == "link"
            && match self.profile {
                crate::Profile::Web | crate::Profile::Watch => true,
                crate::Profile::Terminal => false,
            }
            && !has("role")
            && !children.is_empty()
            && children.iter().all(words);
        if !(run || block) {
            return None;
        }
        let span = href.map_or(contract_syntax::Span::default(), |a| a.value.span());
        let word = |w: &str| Expr::Str(w.into(), span);
        Some(match href.map(|a| &a.value) {
            Some(Expr::Str(to, _)) if to.is_empty() => return None,
            // A written target, a template with words of its own, or a
            // block `link` that is its `press`: a link whatever happens.
            None | Some(Expr::Str(..)) => word("LinkText"),
            Some(Expr::Template(parts, _))
                if parts
                    .iter()
                    .any(|p| matches!(p, TemplatePart::Text(t) if !t.is_empty())) =>
            {
                word("LinkText")
            }
            Some(to) => {
                let empty = Expr::Binary(BinOp::Eq, to.clone().into(), word("").into(), span);
                Expr::Ternary(
                    Box::new(empty),
                    Box::new(word("inherit")),
                    Box::new(word("LinkText")),
                    span,
                )
            }
        })
    }
}
