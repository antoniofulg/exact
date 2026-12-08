// Prototype accessors so `<form>` controls named after DOM properties cannot shadow them in browser walks.
let parentElGet, parentNodeGet, nodeTypeGet;
const hasAttr = (el, name) => !!(el && (globalThis.Element?.prototype?.hasAttribute && el instanceof Element
  ? Element.prototype.hasAttribute.call(el, name) : el.hasAttribute?.(name)));
const getAttr = (el, name) => !el ? null : (globalThis.Element?.prototype?.getAttribute && el instanceof Element
  ? Element.prototype.getAttribute.call(el, name) : el.getAttribute?.(name) ?? null);
const matchesEl = (el, sel) => !!(el && (globalThis.Element?.prototype?.matches && el instanceof Element
  ? Element.prototype.matches.call(el, sel) : el.matches?.(sel)));
const parentEl = (el) => {
  if (!el) return null;
  if (globalThis.Node?.prototype && el instanceof Node) {
    parentElGet ??= Object.getOwnPropertyDescriptor(Node.prototype, "parentElement")?.get ?? false;
    return parentElGet ? parentElGet.call(el) : el.parentElement ?? null;
  }
  return el.parentElement ?? null;
};
const parentNodeOf = (el) => {
  if (!el) return null;
  if (globalThis.Node?.prototype && el instanceof Node) {
    parentNodeGet ??= Object.getOwnPropertyDescriptor(Node.prototype, "parentNode")?.get ?? false;
    return parentNodeGet ? parentNodeGet.call(el) : el.parentNode ?? null;
  }
  return el.parentNode ?? null;
};
const nodeTypeOf = (el) => {
  if (!el) return 0;
  if (globalThis.Node?.prototype && el instanceof Node) {
    nodeTypeGet ??= Object.getOwnPropertyDescriptor(Node.prototype, "nodeType")?.get ?? false;
    return nodeTypeGet ? nodeTypeGet.call(el) : el.nodeType ?? 0;
  }
  return el.nodeType ?? 0;
};
// A view presence is taking out (presence-glue.js `exit`) is no input of the projection: it keeps what the last
// projection wrote until it is removed. Attribute and parent walks also work in the server renderer's DOM.
export const leaving = (el) => hasAttr(el, "data-exiting");
export const live = (el) => {
  for (let n = el; n; n = parentEl(n)) {
    if (leaving(n)) {
      return false;
    }
  }
  return true;
};
export const listRow = (el) => [...el.children].find((c) => !leaving(c));
export function viewChildren(el) {
  return [...el?.children ?? []].flatMap((c) => hasAttr(c, "data-exact-list-item") ? [listRow(c)].filter(Boolean) : [c]);
}
export const liveChildren = (el) => viewChildren(el).filter((child) => !leaving(child));
// Semantic list items keep the row's own element and contribute no layout box.
export function viewParent(el) {
  const p = parentEl(el);
  return hasAttr(p, "data-exact-list-item") ? parentEl(p) : p;
}
export const listOwner = (p) => p?.$listOwner ?? (p?.hasAttribute?.("data-exact-list") ? p : null);
const concreteRole = /^(?:alert|alertdialog|application|article|banner|blockquote|button|caption|cell|checkbox|code|columnheader|combobox|comment|complementary|contentinfo|definition|deletion|dialog|directory|doc-abstract|doc-acknowledgments|doc-afterword|doc-appendix|doc-backlink|doc-biblioentry|doc-bibliography|doc-biblioref|doc-chapter|doc-colophon|doc-conclusion|doc-cover|doc-credit|doc-credits|doc-dedication|doc-endnote|doc-endnotes|doc-epigraph|doc-epilogue|doc-errata|doc-example|doc-footnote|doc-foreword|doc-glossary|doc-glossref|doc-index|doc-introduction|doc-noteref|doc-notice|doc-pagebreak|doc-pagefooter|doc-pageheader|doc-pagelist|doc-part|doc-preface|doc-prologue|doc-pullquote|doc-qna|doc-subtitle|doc-tip|doc-toc|document|emphasis|feed|figure|form|generic|graphics-document|graphics-object|graphics-symbol|grid|gridcell|group|heading|image|img|insertion|link|list|listbox|listitem|log|main|mark|marquee|math|menu|menubar|menuitem|menuitemcheckbox|menuitemradio|meter|navigation|none|note|option|paragraph|presentation|progressbar|radio|radiogroup|region|row|rowgroup|rowheader|scrollbar|search|searchbox|sectionfooter|sectionheader|separator|slider|spinbutton|status|strong|subscript|suggestion|superscript|switch|tab|table|tablist|tabpanel|term|textbox|time|timer|toolbar|tooltip|tree|treegrid|treeitem)$/i, listRole = (el) => {
  const r = el.getAttribute("role");
  return r === "list" || r === "listitem" || r === "directory" ? r : r?.split(/[\t\n\f\r ]+/).find((r) => concreteRole.test(r))?.toLowerCase();
};
// Concrete roles from kernel/tables/schema.json; aria-roles.test.mjs holds them equal.
const listOwnerRole = (el) => !el || !el.hasAttribute("role") ? "list" : listRole(el);
function listItemRole(ownerRole, rowRole, fixed = false) {
  return !fixed && (ownerRole === "list" || ownerRole === "directory") && rowRole !== "listitem"
    ? "listitem" : "presentation";
}

export function listItem(el, owner) {
  const p = el.parentElement;
  owner ??= listOwner(p?.hasAttribute("data-exact-list-item") ? p.parentNode : p);
  const marker = el.localName === "dialog" || el.hasAttribute("popover") ? "layer" : "";
  const role = listItemRole(listOwnerRole(owner), listRole(el), el.$collectionFixed || p?.$collectionFixed);
  if (p?.hasAttribute("data-exact-list-item")) {
    if (p.getAttribute("data-exact-list-item") !== marker) {
      p.setAttribute("data-exact-list-item", marker);
    }
    if (p.getAttribute("role") !== role) {
      p.setAttribute("role", role);
    }
    return p;
  }
  const w = document.createElement("div");
  w.setAttribute("role", role);
  w.setAttribute("data-exact-list-item", marker);
  w.style.setProperty("display", "contents");
  w.append(el);
  return w;
}

// kernel/src/props.rs `list_item_roles` holds the same table for the compiler and the prerender.
const itemRoles = new Map([
  ["list", ["listitem"]], ["directory", ["listitem"]], ["listbox", ["option"]],
  ["menu", ["menuitem", "menuitemcheckbox", "menuitemradio"]],
  ["menubar", ["menuitem", "menuitemcheckbox", "menuitemradio"]],
  ["grid", ["row"]], ["tablist", ["tab"]], ["radiogroup", ["radio"]], ["feed", ["article"]],
]);
// Menu rows without a role of their own take the role of the platform menu's items (LLP 1021).
export const menuItemSelector = "button, a[href], [data-exact-menuitem]";
const menuItemMark = "data-exact-menuitem";
const nativeMenuItem = el => el.matches("button, a[href]");
function parentElementOf(node) {
  let parent = parentNodeOf(node) ?? node?.$parent;
  while (nodeTypeOf(parent) === 11) parent = parent.$parent;
  return nodeTypeOf(parent) === 1 ? parent : null;
}
function menuAncestor(el, wrapper, owner) {
  for (let parent = parentElementOf(el); parent; parent = parent === wrapper ? (owner ?? parentElementOf(parent)) : parentElementOf(parent)) {
    const role = getAttr(parent, "role");
    if (role === "menu") return true;
    if (role?.startsWith("menuitem") || matchesEl(parent, "[popover], dialog, button, a[href]")) break;
  }
  return false;
}

function writeMenuItemRole(el, wrapper, owner) {
  if (!el?.matches(menuItemSelector)) return;
  if (el.hasAttribute(menuItemMark) && el.getAttribute("role") !== "menuitem") el.removeAttribute(menuItemMark);
  const ours = el.hasAttribute(menuItemMark);
  if (!ours && el.hasAttribute("role")) return;
  const item = nativeMenuItem(el) && menuAncestor(el, wrapper, owner);
  if (item === ours) return;
  if (item) el.setAttribute("role", "menuitem");
  else el.removeAttribute("role");
  el.toggleAttribute(menuItemMark, item);
}

// An author's `role` is never the projection's, even where it is the same word: writing one takes the element from
// writeMenuItemRole, which would otherwise take it off where the element leaves its menu.
export const authorRole = el => el.removeAttribute(menuItemMark);
// Whether the element's role is the menu projection's, which a role bound to none leaves in place.
export const projectedRole = el => el.hasAttribute(menuItemMark);

export function syncMenuItem(el) {
  const wrapper = virtualRowFor(el);
  const row = wrapper && listRow(wrapper);
  if (wrapper?.$listPosition && (el === row || (el.id && row?.getAttribute("swipeContent") === el.id))) {
    syncVirtualRow(wrapper);
  } else {
    writeMenuItemRole(el);
  }
}

// A page rendered at build carries the roles menu-rows.js gives on the live page, so a position written on a menu's
// plain button means what it says before that loads (the Rust renderer's host/web/src/roles.rs `menu_item`).
export function markMenuItems(root) {
  for (const el of root.getElementsByTagName("*")) if (el.localName === "button" || el.localName === "a") syncMenuItem(el);
}

export const virtualRowRoleAttr = name =>
  name === "role" || name === "id" || name === "swipeContent" || name === "type" || name === "href" || name === "popover";

function rowRole(el) {
  if (!el) return;
  const radio = el.localName === "input" && el.getAttribute("type")?.toLowerCase() === "radio";
  return listRole(el) ?? (radio ? "radio" : el.localName === "article" ? "article" : undefined);
}

function containingVirtualRow(el) {
  for (let node = el; node; node = parentEl(node)) {
    if (hasAttr(node, "data-listitemkey")) return node;
  }
}

function swipeContent(wrapper, row) {
  const name = row?.getAttribute("swipeContent");
  if (!name) return null;
  for (const content of row.getElementsByTagName("*")) {
    if (content.id === name && containingVirtualRow(content) === wrapper && live(content)) return content;
  }
  return null;
}

function roleBearer(wrapper, ownerRole, wrapperRole, row, swipe) {
  if (wrapperRole === "listitem") return wrapper;
  const roles = itemRoles.get(ownerRole);
  if (roles?.includes(rowRole(row))) return row;
  return roles?.includes(rowRole(swipe)) ? swipe : null;
}

export function virtualRowFor(el) {
  const wrapper = containingVirtualRow(el);
  if (!wrapper || el === wrapper) return wrapper;
  const row = listRow(wrapper);
  if (el === row || row?.hasAttribute("swipeContent")) return wrapper;
}

const positionAttrs = ["aria-posinset", "aria-setsize"];
// Adoption may change a role before the live row publishes its position.
const renderedPosition = "data-exact-list-position";
export function adoptVirtualRowPosition(el) {
  if (!el.hasAttribute(renderedPosition)) return;
  if (!globalThis.__exactRender) el.removeAttribute(renderedPosition);
  const wrapper = containingVirtualRow(el);
  if (wrapper) {
    wrapper.$listRoleBearer = el;
    el.$listRoleOwner = wrapper;
  }
}

function clearVirtualRowBearer(wrapper) {
  const previous = wrapper.$listRoleBearer;
  if (!previous) return;
  wrapper.$listRoleBearer = null;
  if (previous.$listRoleOwner === wrapper) {
    previous.$listRoleOwner = null;
    for (const attr of positionAttrs) previous.removeAttribute(attr);
    if (globalThis.__exactRender) previous.removeAttribute(renderedPosition);
    if (!wrapper.contains(previous)) writeMenuItemRole(previous);
  }
}

export function syncVirtualRow(wrapper, owner = parentElementOf(wrapper)) {
  const position = wrapper.$listPosition;
  if (!position || !owner || leaving(wrapper)) {
    if (wrapper.$listRoleBearer && (!leaving(wrapper) || !wrapper.contains(wrapper.$listRoleBearer))) {
      clearVirtualRowBearer(wrapper);
    }
    return;
  }
  const ownerRole = listOwnerRole(owner), row = listRow(wrapper);
  const role = listItemRole(ownerRole, row && listRole(row));
  if (wrapper.getAttribute("role") !== role) wrapper.setAttribute("role", role);
  const swipe = swipeContent(wrapper, row);
  writeMenuItemRole(row, wrapper, owner);
  writeMenuItemRole(swipe, wrapper, owner);
  const bearer = position[0] == null || position[1] == null ? null : roleBearer(wrapper, ownerRole, role, row, swipe);
  const previous = wrapper.$listRoleBearer;
  if (previous !== bearer) {
    clearVirtualRowBearer(wrapper);
    if (bearer) {
      if (bearer.$listRoleOwner && bearer.$listRoleOwner !== wrapper && bearer.$listRoleOwner.$listRoleBearer === bearer) {
        bearer.$listRoleOwner.$listRoleBearer = null;
      }
      wrapper.$listRoleBearer = bearer;
      bearer.$listRoleOwner = wrapper;
      if (globalThis.__exactRender) bearer.setAttribute(renderedPosition, "");
    }
  }
  if (bearer) for (const [i, attr] of positionAttrs.entries()) {
    if (bearer.getAttribute(attr) !== String(position[i])) bearer.setAttribute(attr, position[i]);
  }
}
export function syncVirtualRowsFor(el, name, lists) {
  if (name !== undefined && !virtualRowRoleAttr(name)) return;
  const wrapper = virtualRowFor(el);
  if (wrapper) syncVirtualRow(wrapper);
  const ancestorAttr = name === "role" || name === "popover" || name === "href";
  if (lists && ancestorAttr) {
    for (const list of lists.values()) if (el.contains(list.el)) {
      for (const { wrapper } of list.mounted) syncVirtualRow(wrapper, list.el);
    }
  } else if (ancestorAttr && el.$list) {
    for (const { wrapper } of el.$list.mounted) syncVirtualRow(wrapper, el);
  }
}
export function watchVirtualLists(frag, lists) {
  if (!lists?.size) return null;
  const held = [];
  for (const list of lists.values()) if (frag.contains(list.el)) held.push(list);
  return held.length ? () => {
    for (const list of held) for (const { wrapper } of list.mounted) syncVirtualRow(wrapper, list.el);
  } : null;
}
// The marker keeps top-layer rows out of the modal card’s body count.
export function syncListItemRoles(el) {
  if (el.parentElement?.hasAttribute("data-exact-list-item")) {
    listItem(el);
  }
  if (el.hasAttribute("data-exact-list")) {
    for (const w of el.children) {
      if (w.hasAttribute("data-exact-list-item")) {
        listItem(listRow(w), el);
      }
    }
  }
}
export function unwrapListItem(el) {
  if (!el?.hasAttribute?.("data-exact-list-item")) {
    return el;
  }
  const child = listRow(el);
  el.before(...el.childNodes);
  el.remove();
  return child;
}
