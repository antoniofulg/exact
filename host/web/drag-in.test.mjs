// The web's drag into the page (LLP 1094.001 D1, D2): which drags a node with `drop` takes, a field's text drag
// staying the field's, and what a drop's text and link are. The drop itself is the UI Gallery drive's
// (`apps/ui-gallery/drag.test.contract`).
import { test, expect } from 'bun:test';
import { FIELDS, carries, evaluateAt, offerFromTransfer, offerItemsOf, receive, takes, words } from './drag-in.js';
import { began, ended } from './page-drag.js';

/** A drag carrying `data`, by type, as the browser hands a page its `DataTransfer`. */
const drag = (data, files = false) => ({
  types: [...(files ? ['Files'] : []), ...Object.keys(data)],
  getData: (type) => data[type] ?? '',
});

test('a node takes files, text and links, and leaves a text drag over a field inside it to the field', () => {
  const field = { closest: () => field }, box = { closest: () => null };
  const node = { contains: (el) => el === field || el === box };
  const over = (target, dataTransfer) => takes(node, { target, dataTransfer });
  expect(over(box, drag({ 'text/plain': 'Mount Fuji' }))).toBe(true);
  expect(over(box, drag({ 'text/uri-list': 'https://example.com/' }))).toBe(true);
  expect(over(box, drag({}, true))).toBe(true);
  expect(over(field, drag({ 'text/plain': 'Mount Fuji' }))).toBe(false);
  expect(over(field, drag({}, true))).toBe(true);
  expect(over(box, drag({ 'text/html': '<b>bold</b>' }))).toBe(false);
  // A field whose own node declares `drop` gives it every drag
  expect(takes(field, { target: field, dataTransfer: drag({ 'text/plain': 'Mount Fuji' }) })).toBe(true);
  expect(carries(undefined)).toBe(false);
});

test("a drop's link is its first line of text/uri-list that is neither a comment nor a file", () => {
  const list = '# a comment\r\nfile:///Users/a/notes.txt\r\nhttps://example.com/fuji\r\nhttps://example.com/other';
  expect(words(drag({ 'text/uri-list': list, 'text/plain': 'Mount Fuji' }))).toEqual({ text: 'Mount Fuji', url: 'https://example.com/fuji' });
  expect(words(drag({ 'text/uri-list': 'mailto:a@example.com' }))).toEqual({ text: '', url: 'mailto:a@example.com' });
  expect(words(drag({ 'text/uri-list': 'FILE:///tmp/a' }))).toEqual({ text: '', url: '' });
  // A lone surrogate, which the runner's JSON cannot read, becomes U+FFFD
  expect(words(drag({ 'text/plain': 'a\ud800b' })).text).toBe('a\ufffdb');
});

test('a node takes a link alone over a field, which HTML inserts only as plain text', () => {
  const field = { closest: () => field }, node = { contains: () => true };
  expect(takes(node, { target: field, dataTransfer: drag({ 'text/uri-list': 'https://example.com/' }) })).toBe(true);
  expect(takes(node, { target: field, dataTransfer: drag({ 'text/uri-list': 'https://example.com/', 'text/plain': 'https://example.com/' }) })).toBe(false);
});

test("a drop's text arrives at once and its files once minted, and a drop that delivered nothing is a leave", async () => {
  const pdf = { name: 'a.pdf' };
  const fileItem = { kind: 'file', getAsFile: () => pdf, getAsFileSystemHandle: () => Promise.resolve('handle'), webkitGetAsEntry: () => null };
  const dropOf = (data, items = []) => {
    const heard = [];
    const event = { dataTransfer: { ...drag(data, items.length > 0), items, files: items.map(() => pdf) }, exactLeave: () => heard.push('leave') };
    return { event, heard };
  };
  const delivered = [];
  const deliver = (...args) => { delivered.push(args); return true; };
  const text = dropOf({ 'text/plain': 'Mount Fuji' });
  await receive(text.event, null, deliver, () => {});
  expect([delivered.pop(), text.heard]).toEqual([[[], 'Mount Fuji', '', ['text/plain'], []], []]);
  const files = dropOf({ 'text/plain': 'caption' }, [fileItem]);
  await receive(files.event, () => ({ dropped: async (handles) => handles.map((h) => `doc:/1/${h}`) }), deliver, () => {});
  expect([delivered.pop(), files.heard]).toEqual([[['doc:/1/handle'], 'caption', '', ['application/pdf', 'files', 'text/plain'], []], []]);
  // A mint that fails leaves the text, and one with nothing left is the leave
  const failed = dropOf({ 'text/plain': 'kept' }, [fileItem]);
  await receive(failed.event, () => ({ dropped: async () => { throw new Error('no room'); } }), deliver, () => {});
  expect(delivered.pop()).toEqual([[], 'kept', '', ['application/pdf', 'files', 'text/plain'], []]);
  const nothing = dropOf({}, [fileItem]), said = [];
  await receive(nothing.event, () => ({ dropped: async () => [] }), deliver, (line) => said.push(line));
  expect(nothing.heard).toEqual(['leave']);
  expect(said).toEqual(['drop: the browser handed over no file', 'drop: refused: nothing it carried arrived']);
  // A node gone by the time its files arrive is the leave too
  const gone = dropOf({}, [fileItem]);
  await receive(gone.event, () => ({ dropped: async () => ['doc:/1/a.pdf'] }), () => false, () => {});
  expect(gone.heard).toEqual(['leave']);
});

test('a drop that waits for its files says so before its action and lands after it', async () => {
  const fileItem = { kind: 'file', getAsFileSystemHandle: () => Promise.resolve('handle'), webkitGetAsEntry: () => null };
  const order = [];
  const event = { dataTransfer: { ...drag({}, true), items: [fileItem], files: [{ name: 'a.pdf' }] },
    exactWaits: () => { order.push('waits'); return () => true; }, exactLands: () => order.push('lands') };
  await receive(event, () => ({ dropped: async () => ['doc:/1/a.pdf'] }), () => { order.push('drop'); return true; }, () => {});
  expect(order).toEqual(['waits', 'drop', 'lands']);
});

test("a drop of the page's own drag takes the files it carries as links from the page's origin", async () => {
  const photo = 'https://app.example/assets/drag-photo.jpg', site = 'https://example.com/';
  began([{ href: photo, name: 'Glasshouse.jpg', type: 'image/jpeg' }]);
  const fetchBefore = globalThis.fetch, asked = [];
  globalThis.fetch = async (href) => { asked.push(href); return new Response(new Blob(['jpeg'])); };
  try {
    const minted = [], delivered = [];
    const glue = () => ({ dropped: async (handles, files) => { minted.push(...files); return files.map((f) => `doc:/1/${f.name}`); } });
    const dropOf = (list) => ({ dataTransfer: { ...drag({ 'text/uri-list': list, 'text/plain': 'caption' }), items: [], files: [] } });
    await receive(dropOf(`${site}\r\n${photo}`), glue, (...args) => { delivered.push(args); return true; }, () => {});
    expect(delivered.pop()).toEqual([['doc:/1/Glasshouse.jpg'], 'caption', site, ['files', 'image/jpeg', 'text/plain', 'text/uri-list'], []]);
    expect([asked, minted.map((f) => [f instanceof File, f.name, f.type])]).toEqual([[photo], [[true, 'Glasshouse.jpg', 'image/jpeg']]]);
    // A drop without the drag's links is another's, and takes no file of the page's
    await receive(dropOf(site), glue, (...args) => { delivered.push(args); return true; }, () => {});
    expect([delivered.pop(), asked.length]).toEqual([[[], 'caption', site, ['text/plain', 'text/uri-list'], []], 1]);
    // Once the drag has ended, a drop with its links is another's too
    ended();
    await receive(dropOf(photo), glue, (...args) => { delivered.push(args); return true; }, () => {});
    expect([delivered.pop(), asked.length]).toEqual([[[], 'caption', photo, ['text/plain', 'text/uri-list'], []], 1]);
  } finally {
    globalThis.fetch = fetchBefore;
    ended();
  }
});

test('carrier-kind disjointness: a file item labeled x-exact/* matches files only, never custom items', async () => {
  const hostileFile = { kind: 'file', type: 'x-exact/landmark', getAsFileSystemHandle: () => Promise.resolve(null), webkitGetAsEntry: () => null };
  const targetCustom = { getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : null) };
  const targetFiles = { getAttribute: (k) => (k === 'data-dropaccept' ? 'files' : null) };
  const dt = {
    types: ['Files', 'x-exact/landmark'],
    items: [hostileFile],
    files: [{ name: 'evil.dat', type: 'x-exact/landmark' }],
    getData: (t) => (t === 'x-exact/landmark' ? 'spoofed' : ''),
  };
  expect(takes(targetCustom, { target: targetCustom, dataTransfer: dt })).toBe(false);
  expect(takes(targetFiles, { target: targetFiles, dataTransfer: dt })).toBe(true);

  const delivered = [], left = [];
  await receive({ dataTransfer: dt, exactLeave: () => left.push('leave') }, () => ({ dropped: async () => ['doc:/1/evil.dat'] }), (...args) => { delivered.push(args); return true; }, () => {}, targetCustom);
  expect(delivered).toEqual([]);
  expect(left).toEqual(['leave']);

  await receive({ dataTransfer: dt }, () => ({ dropped: async () => ['doc:/1/evil.dat'] }), (...args) => { delivered.push(args); return true; }, () => {}, targetFiles);
  expect(delivered.pop()).toEqual([['doc:/1/evil.dat'], '', '', ['files'], []]);
});

test('release-time snapshot filters channels, preserves empty custom data="", and skips unpermitted file minting', async () => {
  const photo = { name: 'photo.png', type: 'image/png' }, doc = { name: 'doc.pdf', type: 'application/pdf' };
  const pngItem = { kind: 'file', type: 'image/png', getAsFile: () => photo, getAsFileSystemHandle: () => Promise.resolve('h-png'), webkitGetAsEntry: () => null };
  const pdfItem = { kind: 'file', type: 'application/pdf', getAsFile: () => doc, getAsFileSystemHandle: () => Promise.resolve('h-pdf'), webkitGetAsEntry: () => null };
  const customA = { kind: 'string', type: 'x-exact/landmark' };
  const customB = { kind: 'string', type: 'x-exact/tag' };
  const textItem = { kind: 'string', type: 'text/plain' };

  let mintedCalls = 0;
  const glue = () => ({ dropped: async (handles, files) => { mintedCalls++; return files.map((f, i) => `doc:/${i + 1}/${f.name}`); } });

  // Custom-only target skips file minting and words, selects first custom token in dropAccept declaration order.
  const customTarget = { getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/tag, x-exact/landmark' : null) };
  const dt = {
    types: ['Files', 'text/plain', 'x-exact/landmark', 'x-exact/tag'],
    items: [pngItem, pdfItem, textItem, customA, customB],
    files: [photo, doc],
    getData: (t) => ({ 'text/plain': 'caption', 'x-exact/landmark': '1001', 'x-exact/tag': '' }[t] ?? ''),
  };
  const delivered = [];
  await receive({ dataTransfer: dt }, glue, (...args) => { delivered.push(args); return true; }, () => {}, customTarget);
  expect(mintedCalls).toBe(0);
  expect(delivered.pop()).toEqual([[], '', '', ['application/pdf', 'files', 'image/png', 'text/plain', 'x-exact/landmark', 'x-exact/tag'], [[0, 'x-exact/tag', '']]]);

  // Image-only target filters [photo.png, doc.pdf] BEFORE minting so doc.pdf never mints a doc: handle.
  const imageTarget = { getAttribute: (k) => (k === 'data-dropaccept' ? 'image/*' : null) };
  await receive({ dataTransfer: dt }, glue, (...args) => { delivered.push(args); return true; }, () => {}, imageTarget);
  expect(mintedCalls).toBe(1);
  expect(delivered.pop()).toEqual([['doc:/1/photo.png'], '', '', ['application/pdf', 'files', 'image/png', 'text/plain', 'x-exact/landmark', 'x-exact/tag'], []]);

  // dropReject exact UTF-8 byte equality (NFC vs NFD distinct) rejects exact match and fires leave when zero survive.
  const rejectTarget = {
    getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : k === 'data-dropreject' ? 'Caf%C3%A9\n' : null),
  };
  const nfcDt = { types: ['x-exact/landmark'], items: [customA], files: [], getData: (t) => (t === 'x-exact/landmark' ? 'Caf\u00e9' : '') };
  const nfdDt = { types: ['x-exact/landmark'], items: [customA], files: [], getData: (t) => (t === 'x-exact/landmark' ? 'Cafe\u0301' : '') };
  const left = [];
  await receive({ dataTransfer: nfcDt, exactLeave: () => left.push('leave') }, glue, (...args) => { delivered.push(args); return true; }, () => {}, rejectTarget);
  expect(delivered).toEqual([]);
  expect(left).toEqual(['leave']);
  await receive({ dataTransfer: nfdDt }, glue, (...args) => { delivered.push(args); return true; }, () => {}, rejectTarget);
  expect(delivered.pop()).toEqual([[], '', '', ['x-exact/landmark'], [[0, 'x-exact/landmark', 'Cafe\u0301']]]);
});

test('editable-field precedence: explicit ancestor matching files or x-exact/* claims over field; non-matching keeps field', () => {
  const field = { closest: () => field };
  const ancestor = {
    attrs: { 'data-dropaccept': 'x-exact/landmark' },
    getAttribute(k) { return this.attrs[k] ?? null; },
    contains: (el) => el === field || el === ancestor,
  };
  const customAndText = {
    types: ['text/plain', 'x-exact/landmark'],
    items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/landmark' }],
    getData: () => '',
  };
  const textOnly = {
    types: ['text/plain'],
    items: [{ kind: 'string', type: 'text/plain' }],
    getData: () => '',
  };
  expect(takes(ancestor, { target: field, dataTransfer: customAndText })).toBe(true);
  expect(takes(ancestor, { target: field, dataTransfer: textOnly })).toBe(false);
});

test('custom x-exact/* strictly requires an item.kind === "string" carrier and rejects lone UTF-16 surrogates', async () => {
  const customTarget = { getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : null) };
  // Missing `items` or empty `items` cannot manufacture custom entries from `dataTransfer.types`
  const noItemsDt = { types: ['x-exact/landmark'], getData: () => '1001' };
  const emptyItemsDt = { types: ['x-exact/landmark'], items: [], files: [], getData: () => '1001' };
  expect(takes(customTarget, { target: customTarget, dataTransfer: noItemsDt })).toBe(false);
  expect(takes(customTarget, { target: customTarget, dataTransfer: emptyItemsDt })).toBe(false);
  expect(offerFromTransfer(noItemsDt, null).items).toEqual([]);
  expect(offerFromTransfer(emptyItemsDt, null).items).toEqual([]);

  const delivered = [], left = [], said = [];
  await receive(
    { dataTransfer: emptyItemsDt, exactLeave: () => left.push('leave') },
    null,
    (...args) => { delivered.push(args); return true; },
    (line) => said.push(line),
    customTarget,
  );
  expect(delivered).toEqual([]);
  expect(left).toEqual(['leave']);

  // Lone UTF-16 surrogate in custom payload is rejected (not silently coerced to U+FFFD)
  const badSurrogateDt = {
    types: ['x-exact/landmark'],
    items: [{ kind: 'string', type: 'x-exact/landmark' }],
    files: [],
    getData: () => 'bad\ud800value',
  };
  const surrDelivered = [], surrLeft = [], surrSaid = [];
  await receive(
    { dataTransfer: badSurrogateDt, exactLeave: () => surrLeft.push('leave') },
    null,
    (...args) => { surrDelivered.push(args); return true; },
    (line) => surrSaid.push(line),
    customTarget,
  );
  expect(surrDelivered).toEqual([]);
  expect(surrLeft).toEqual(['leave']);
  expect(surrSaid[0]).toBe('drop: custom drag data is not valid Unicode');
});

test('nested legacy ancestor over field yields so outer explicit ancestor claiming x-exact/* or files wins', () => {
  const field = {
    isConnected: true,
    closest: (sel) => (sel.includes('textarea') ? field : null),
    contains: (el) => el === field,
    getAttribute: () => null,
    parentNode: null,
  };
  const legacyInner = {
    isConnected: true,
    exactDrop: { allowed: () => true },
    closest: () => null,
    contains: (el) => el === field || el === legacyInner,
    getAttribute: () => null,
    parentNode: null,
  };
  const explicitOuter = {
    isConnected: true,
    exactDrop: { allowed: () => true },
    closest: () => null,
    contains: (el) => el === field || el === legacyInner || el === explicitOuter,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : null),
    parentNode: null,
  };
  field.parentNode = legacyInner;
  legacyInner.parentNode = explicitOuter;

  const customAndTextOffer = offerFromTransfer({
    types: ['text/plain', 'x-exact/landmark'],
    items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/landmark' }],
    effectAllowed: 'copy',
  }, null);
  const res = evaluateAt(field, customAndTextOffer);
  expect(res.owner).toBe(explicitOuter);
  expect(res.verdict).toBe('copy');

  // If inner is an explicit non-yielding forbidden target (e.g. files-only vs link-only drag), inner still wins as forbidden.
  const explicitInner = {
    isConnected: true,
    exactDrop: { allowed: () => true },
    closest: () => null,
    contains: (el) => el === field || el === explicitInner,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'files' : null),
    parentNode: explicitOuter,
  };
  field.parentNode = explicitInner;
  const linkOnlyOffer = offerFromTransfer({
    types: ['text/uri-list'],
    items: [{ kind: 'string', type: 'text/uri-list' }],
    effectAllowed: 'copy',
  }, null);
  const innerRes = evaluateAt(field, linkOnlyOffer);
  expect(innerRes.owner).toBe(explicitInner);
  expect(innerRes.verdict).toBe('forbidden');
});

test('receive skips disallowed getData reads and preserves offered types even for empty string payloads', async () => {
  const reads = [];
  const dt = {
    types: ['text/plain', 'text/uri-list', 'x-exact/landmark'],
    items: [
      { kind: 'string', type: 'text/plain' },
      { kind: 'string', type: 'text/uri-list' },
      { kind: 'string', type: 'x-exact/landmark' },
    ],
    files: [],
    getData: (t) => {
      reads.push(t);
      if (t === 'x-exact/landmark') return '42';
      return '';
    },
  };
  const customOnly = { getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : null) };
  const delivered = [];
  await receive({ dataTransfer: dt }, null, (...args) => { delivered.push(args); return true; }, () => {}, customOnly);
  expect(reads).toEqual(['x-exact/landmark']);
  expect(delivered.pop()).toEqual([[], '', '', ['text/plain', 'text/uri-list', 'x-exact/landmark'], [[0, 'x-exact/landmark', '42']]]);

  // Empty text/plain payload still leaves 'text/plain' in target-independent `e.types`.
  const reads2 = [];
  const dt2 = {
    ...dt,
    getData: (t) => {
      reads2.push(t);
      return t === 'x-exact/landmark' ? '42' : '';
    },
  };
  const bothTarget = { getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain, x-exact/landmark' : null) };
  await receive({ dataTransfer: dt2 }, null, (...args) => { delivered.push(args); return true; }, () => {}, bothTarget);
  expect(reads2).toEqual(['text/plain', 'x-exact/landmark']);
  expect(delivered.pop()).toEqual([[], '', '', ['text/plain', 'text/uri-list', 'x-exact/landmark'], [[0, 'x-exact/landmark', '42']]]);
});

test('same-page drag with authored url equal to shipped file url reports target-independent e.types, and oversized custom data journals a refusal on mixed drops', async () => {
  const { beginLift, endLift } = await import('./page-drag.js');
  const photo = 'https://app.example/assets/a.jpg';
  const makeLift = () => ({
    confirmed: true,
    restored: true,
    node: null,
    hasText: false,
    hasUrl: true,
    filesMeta: [{ href: photo, name: 'a.jpg', type: 'image/jpeg' }],
    customType: 'x-exact/landmark',
    customData: '42',
    refusedOnDrop: false,
  });
  const dt = {
    effectAllowed: 'copy',
    types: ['text/uri-list', 'x-exact/landmark'],
    items: [
      { kind: 'string', type: 'text/uri-list' },
      { kind: 'string', type: 'x-exact/landmark' },
    ],
    files: [],
    getData: (t) => (t === 'text/uri-list' ? photo : t === 'x-exact/landmark' ? '42' : ''),
  };
  const customOnly = { getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : null) };
  const customAndUrl = { getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark, text/uri-list' : null) };
  const got1 = [], got2 = [];
  try {
    beginLift(makeLift());
    await receive({ dataTransfer: dt }, null, (...args) => { got1.push(args); return true; }, () => {}, customOnly);
    beginLift(makeLift());
    await receive({ dataTransfer: dt }, null, (...args) => { got2.push(args); return true; }, () => {}, customAndUrl);
    expect(got1[0][3]).toEqual(['files', 'image/jpeg', 'text/uri-list', 'x-exact/landmark']);
    expect(got2[0][3]).toEqual(got1[0][3]);
  } finally {
    endLift();
  }

  // Oversized 65,537-byte custom value alongside accepted text delivers the text AND journals a refusal.
  const mixedDt = {
    types: ['text/plain', 'x-exact/landmark'],
    items: [
      { kind: 'string', type: 'text/plain' },
      { kind: 'string', type: 'x-exact/landmark' },
    ],
    files: [],
    getData: (t) => (t === 'text/plain' ? 'hello' : t === 'x-exact/landmark' ? 'a'.repeat(65537) : ''),
  };
  const mixedTarget = { getAttribute: (k) => (k === 'data-dropaccept' ? 'text/plain, x-exact/landmark' : null) };
  const delivered = [], said = [];
  await receive({ dataTransfer: mixedDt }, null, (...args) => { delivered.push(args); return true; }, (line) => said.push(line), mixedTarget);
  expect(delivered).toEqual([[[], 'hello', '', ['text/plain', 'x-exact/landmark'], []]]);
  expect(said).toEqual(['drop: custom drag data exceeds 65536 UTF-8 bytes']);
});

test('release resolves unknown-MIME file extension before field precedence, and URL-only target preserves authored URL equal to shipped file URL', async () => {
  const { beginLift, endLift } = await import('./page-drag.js');
  // 1. Unknown-MIME file (Cargo.lock, type="") + text over editable field inside image/png ancestor:
  // hover (empty files) is provisional, release (populated files) resolves application/octet-stream -> field keeps native text.
  const field = {
    isConnected: true,
    closest: (sel) => (sel.includes('textarea') ? field : null),
    contains: (el) => el === field,
    getAttribute: () => null,
    parentNode: null,
  };
  const pngAncestor = {
    isConnected: true,
    exactDrop: { allowed: () => true },
    closest: () => null,
    contains: (el) => el === field || el === pngAncestor,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'image/png' : null),
    parentNode: null,
  };
  field.parentNode = pngAncestor;
  const cargo = { name: 'Cargo.lock', type: '' };
  const cargoReleaseDt = {
    effectAllowed: 'copy',
    types: ['Files', 'text/plain'],
    items: [{ kind: 'file', type: '', getAsFile: () => cargo }, { kind: 'string', type: 'text/plain' }],
    files: [cargo],
  };
  const relRes = evaluateAt(field, offerFromTransfer(cargoReleaseDt, null));
  expect(relRes.verdict).toBe('cancel');

  // 2. Same-page drag with authored url equal to shipped file url (`${photo}\r\n${photo}`) onto URL-only target:
  // strips only the shipped file's trailing entry and delivers the authored url.
  const photo = 'https://app.example/assets/a.jpg';
  const urlOnly = { getAttribute: (k) => (k === 'data-dropaccept' ? 'text/uri-list' : null) };
  const dt = {
    effectAllowed: 'copy',
    types: ['text/uri-list'],
    items: [{ kind: 'string', type: 'text/uri-list' }],
    files: [],
    getData: (t) => (t === 'text/uri-list' ? `${photo}\r\n${photo}` : ''),
  };
  const delivered = [];
  try {
    beginLift({
      confirmed: true,
      restored: true,
      node: null,
      hasText: false,
      hasUrl: true,
      filesMeta: [{ href: photo, name: 'a.jpg', type: 'image/jpeg' }],
      customType: null,
      customData: null,
      refusedOnDrop: false,
    });
    await receive({ dataTransfer: dt }, null, (...args) => { delivered.push(args); return true; }, () => {}, urlOnly);
    expect(delivered).toEqual([[[], '', photo, ['files', 'image/jpeg', 'text/uri-list'], []]]);
  } finally {
    endLift();
  }
});

test('release-time dropReject on external mixed text/custom drag lets native editable field keep text insertion', () => {
  const field = {
    isConnected: true,
    closest: (sel) => (sel.includes('textarea') ? field : null),
    contains: (el) => el === field,
    getAttribute: () => null,
    parentNode: null,
  };
  const ancestor = {
    isConnected: true,
    exactDrop: { allowed: () => true },
    closest: () => null,
    contains: (el) => el === field || el === ancestor,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/card' : k === 'data-dropreject' ? '1002\n' : null),
    parentNode: null,
  };
  field.parentNode = ancestor;

  const externalMixedDt = {
    effectAllowed: 'copy',
    types: ['text/plain', 'x-exact/card'],
    items: [
      { kind: 'string', type: 'text/plain' },
      { kind: 'string', type: 'x-exact/card' },
    ],
    files: [],
    getData: (t) => (t === 'x-exact/card' ? '1002' : t === 'text/plain' ? 'keep me' : ''),
  };
  // Hover (protected mode): external drag cannot inspect custom value yet -> Copy.
  expect(evaluateAt(field, offerFromTransfer(externalMixedDt, null, false)).verdict).toBe('copy');
  // Release (unlocked): external custom value '1002' is excluded by dropReject -> field keeps native text insertion (Cancel).
  expect(evaluateAt(field, offerFromTransfer(externalMixedDt, null, true)).verdict).toBe('cancel');

  // Non-rejected external value '1001' still claims over field (Copy).
  const okDt = { ...externalMixedDt, getData: (t) => (t === 'x-exact/card' ? '1001' : 'keep me') };
  expect(evaluateAt(field, offerFromTransfer(okDt, null, true)).verdict).toBe('copy');

  // Non-field box receiving rejected external custom value refuses synchronously at release (Forbidden).
  expect(evaluateAt(ancestor, offerFromTransfer(externalMixedDt, null, true)).verdict).toBe('forbidden');
});

test('non-editable contenteditable="false" Markdown atom and invalid contenteditable do not suppress hover preventDefault', () => {
  const ancestor = {
    isConnected: true,
    exactDrop: { allowed: () => true },
    closest: () => null,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'x-exact/landmark' : null),
    parentNode: null,
  };
  const editor = {
    localName: 'div',
    isConnected: true,
    isContentEditable: true,
    closest: (sel) => (sel.includes('contenteditable') && !sel.startsWith('[contenteditable="false"') ? editor : null),
    parentNode: ancestor,
  };
  const atom = {
    localName: 'span',
    isConnected: true,
    isContentEditable: false,
    closest: (sel) => (sel.startsWith('[contenteditable="false"') ? atom : sel.includes('contenteditable') ? editor : null),
    contains: (el) => el === atom,
    parentNode: editor,
  };
  editor.contains = (el) => el === editor || el === atom;
  ancestor.contains = (el) => el === ancestor || el === editor || el === atom;

  const mixedExternalOffer = offerFromTransfer({
    effectAllowed: 'copy',
    types: ['text/plain', 'x-exact/landmark'],
    items: [{ kind: 'string', type: 'text/plain' }, { kind: 'string', type: 'x-exact/landmark' }],
  }, null, false);

  // Over the editable editor itself: provisionalFieldClaim is true (preserves native field hover).
  const onEditor = evaluateAt(editor, mixedExternalOffer);
  expect(onEditor.verdict).toBe('copy');
  expect(onEditor.provisionalFieldClaim).toBe(true);

  // Over the contenteditable="false" Markdown atom: NOT an editable field -> provisionalFieldClaim is false (hover calls preventDefault).
  const onAtom = evaluateAt(atom, mixedExternalOffer);
  expect(onAtom.verdict).toBe('copy');
  expect(onAtom.provisionalFieldClaim).toBe(false);

  // Over an invalid contenteditable="invalid" div (and an SVG child inside it whose `isContentEditable` is undefined):
  // `FIELDS` only matches "", "true", and "plaintext-only", so neither matches as an editable field.
  expect(FIELDS).toContain('[contenteditable=""]');
  expect(FIELDS).toContain('[contenteditable="true" i]');
  expect(FIELDS).toContain('[contenteditable="plaintext-only" i]');
  expect(FIELDS).not.toContain('[contenteditable]:not');

  const invalidEditable = {
    localName: 'div',
    isConnected: true,
    isContentEditable: false,
    closest: () => null,
    contains: (el) => el === invalidEditable,
    parentNode: ancestor,
  };
  const svgInInvalid = {
    localName: 'svg',
    namespaceURI: 'http://www.w3.org/2000/svg',
    isConnected: true,
    // Real SVG elements have `isContentEditable === undefined`.
    closest: () => null,
    contains: (el) => el === svgInInvalid,
    parentNode: invalidEditable,
  };
  invalidEditable.contains = (el) => el === invalidEditable || el === svgInInvalid;
  ancestor.contains = (el) => el === ancestor || el === editor || el === atom || el === invalidEditable || el === svgInInvalid;
  const onInvalid = evaluateAt(invalidEditable, mixedExternalOffer);
  expect(onInvalid.verdict).toBe('copy');
  expect(onInvalid.provisionalFieldClaim).toBe(false);
  const onSvgInInvalid = evaluateAt(svgInInvalid, mixedExternalOffer);
  expect(onSvgInInvalid.verdict).toBe('copy');
  expect(onSvgInInvalid.provisionalFieldClaim).toBe(false);

  // Inside an own-drop contenteditable="true" field declaring dropAccept="none", a child with
  // contenteditable="invalid" still resolves `field === ownEditor` so `dropAccept="none"` returns Forbidden.
  const ownEditor = {
    localName: 'div',
    isConnected: true,
    isContentEditable: true,
    exactDrop: { allowed: () => true },
    getAttribute: (k) => (k === 'data-dropaccept' ? 'none' : null),
    closest: (sel) => (sel === FIELDS ? ownEditor : null),
    parentNode: null,
  };
  const invalidChild = {
    localName: 'div',
    isConnected: true,
    isContentEditable: true,
    closest: (sel) => (sel === FIELDS ? ownEditor : null),
    contains: (el) => el === invalidChild,
    parentNode: ownEditor,
  };
  ownEditor.contains = (el) => el === ownEditor || el === invalidChild;
  const onInvalidChild = evaluateAt(invalidChild, mixedExternalOffer);
  expect(onInvalidChild.owner).toBe(ownEditor);
  expect(onInvalidChild.verdict).toBe('forbidden');

  // Inside an own-drop contenteditable="true" editing host declaring dropAccept="none", a nested
  // contenteditable="true" child STILL belongs to the outer editing host (`ownEditor`), so `dropAccept="none"`
  // returns Forbidden instead of yielding to native insertion.
  const nestedEditableChild = {
    localName: 'div',
    isConnected: true,
    isContentEditable: true,
    closest: (sel) => (sel === FIELDS ? nestedEditableChild : null),
    contains: (el) => el === nestedEditableChild,
    parentNode: ownEditor,
  };
  ownEditor.contains = (el) => el === ownEditor || el === invalidChild || el === nestedEditableChild;
  const onNestedTrue = evaluateAt(nestedEditableChild, mixedExternalOffer);
  expect(onNestedTrue.owner).toBe(ownEditor);
  expect(onNestedTrue.verdict).toBe('forbidden');

  // HTML <div> inside <svg><foreignObject> inside ownEditor still walks across non-XHTML wrappers to ownEditor.
  const svgWrap = { localName: 'svg', namespaceURI: 'http://www.w3.org/2000/svg', isConnected: true, parentNode: ownEditor };
  const foWrap = { localName: 'foreignobject', namespaceURI: 'http://www.w3.org/2000/svg', isConnected: true, parentNode: svgWrap };
  const foDiv = {
    localName: 'div',
    namespaceURI: 'http://www.w3.org/1999/xhtml',
    isConnected: true,
    isContentEditable: true,
    closest: () => null,
    contains: (el) => el === foDiv,
    parentNode: foWrap,
  };
  ownEditor.contains = (el) => el === ownEditor || el === invalidChild || el === nestedEditableChild || el === svgWrap || el === foWrap || el === foDiv;
  const onForeignObject = evaluateAt(foDiv, mixedExternalOffer);
  expect(onForeignObject.owner).toBe(ownEditor);
  expect(onForeignObject.verdict).toBe('forbidden');
});

test('directory named Pictures.png does not claim an image/png drop away from an editable field', async () => {
  const dirEntry = {
    kind: 'file',
    type: '',
    webkitGetAsEntry: () => ({ isDirectory: true, isFile: false, name: 'Pictures.png' }),
  };
  const dirFile = new File([], 'Pictures.png', { type: '' });
  const dt = {
    types: ['Files', 'text/plain'],
    items: [dirEntry, { kind: 'string', type: 'text/plain' }],
    files: [dirFile],
    effectAllowed: 'copy',
    getData: (t) => (t === 'text/plain' ? 'keep me' : ''),
  };

  // Directory items carry `has_file: true`, empty `file_mimes`, and `unknown_file_type: false`.
  const items = offerItemsOf(dt, null);
  expect(items[0].has_file).toBe(true);
  expect(items[0].file_mimes).toEqual([]);
  expect(items[0].unknown_file_type).toBe(false);

  // During Chromium protected-mode hover, `webkitGetAsEntry()` returns null and `item.type` may carry
  // a filename-guessed MIME (`image/png`) for a directory named `Pictures.png`. Over an editable `<input>`
  // inside `dropAccept="image/png"`, external MIME-specific file claims MUST stay provisional so hover
  // preserves native text insertion if release reveals a directory.
  const hoverDt = {
    types: ['Files', 'text/plain'],
    items: [{ kind: 'file', type: 'image/png', webkitGetAsEntry: () => null }, { kind: 'string', type: 'text/plain' }],
    files: [],
    effectAllowed: 'copy',
  };
  const imgAncestor = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'image/png' : null),
    closest: () => null,
    exactDrop: { allowed: () => true },
    parentNode: null,
  };
  const field = {
    localName: 'input',
    isConnected: true,
    getAttribute: () => null,
    closest: (sel) => (sel.includes('input') ? field : null),
    contains: (el) => el === field,
    parentNode: imgAncestor,
  };
  imgAncestor.contains = (el) => el === imgAncestor || el === field;

  const hoverRes = evaluateAt(field, offerFromTransfer(hoverDt, null, false));
  expect(hoverRes.verdict).toBe('copy');
  expect(hoverRes.provisionalFieldClaim).toBe(true);

  // Over an editable `<input>` inside `dropAccept="image/png"`, directory `Pictures.png` does NOT match
  // `image/png`, so the field keeps native plain-text editing (`verdict === 'cancel'`).
  const offer = offerFromTransfer(dt, null, true);
  const res = evaluateAt(field, offer);
  expect(res.owner).toBeNull();
  expect(res.verdict).toBe('cancel');

  // Over a non-editable `image/png` target, directory `Pictures.png` alone is Forbidden.
  const dirOnlyDt = {
    types: ['Files'],
    items: [dirEntry],
    files: [dirFile],
    effectAllowed: 'copy',
    getData: () => '',
  };
  const imgOnly = evaluateAt(imgAncestor, offerFromTransfer(dirOnlyDt, null, true));
  expect(imgOnly.owner).toBe(imgAncestor);
  expect(imgOnly.verdict).toBe('forbidden');

  // Over a `files` target, directory `Pictures.png` is accepted and `e.types` reports `['files']` (never `image/png`).
  const filesZone = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'files' : null),
    closest: () => null,
    contains: () => true,
    exactDrop: { allowed: () => true },
    parentNode: null,
  };
  const filesRes = evaluateAt(filesZone, offerFromTransfer(dirOnlyDt, null, true));
  expect(filesRes.verdict).toBe('copy');
  let deliveredTypes = null;
  await receive(
    { dataTransfer: dirOnlyDt, exactDropMeta: { rule: filesRes.rule, reject: [], types: ['files'], lift: null } },
    async () => ({ dropped: () => ['doc:/1/Pictures.png'] }),
    (_files, _text, _url, types) => { deliveredTypes = types; return true; },
    () => {},
    filesZone,
  );
  expect(deliveredTypes).toEqual(['files']);
});

test('dragEvent and receive register async file drops with track before a throwing exactRelease runs', async () => {
  const { dragEvent } = await import('./drag-in.js');
  let resolveDrop;
  const droppedPromise = new Promise((resolve) => { resolveDrop = resolve; });
  const file = new File(['abc'], 'note.txt', { type: 'text/plain' });
  const dt = {
    types: ['Files'],
    items: [{ kind: 'file', type: 'text/plain' }],
    files: [file],
    effectAllowed: 'copy',
    getData: () => '',
  };
  const el = {
    localName: 'div',
    isConnected: true,
    getAttribute: () => null,
    closest: () => null,
    contains: () => true,
    exactDrop: { allowed: () => true },
    parentNode: null,
  };
  const tracked = [];
  const fired = [];
  const ev = {
    dataTransfer: dt,
    exactDropAt: { el, line: '1,2,3,4,0' },
    exactDropMeta: { rule: { kind: 'omitted' }, reject: [], types: ['files', 'text/plain'], lift: null },
    preventDefault() {},
    stopPropagation() {},
    exactRelease() { throw new Error('ancestor dragleave threw'); },
  };
  expect(() => dragEvent('drop', el, ev, {
    fire: (kind, payload) => fired.push([kind, payload]),
    line: () => '1,2,3,4,0',
    live: () => true,
    track: (p) => tracked.push(p),
    glue: async () => ({ dropped: () => droppedPromise }),
    say: () => {},
  })).toThrow('ancestor dragleave threw');
  expect(tracked.length).toBe(1);
  expect(fired).toEqual([]);
  resolveDrop(['doc:/1/note.txt']);
  await tracked[0];
  expect(fired.length).toBe(1);
  expect(fired[0][0]).toBe(38);
});

test('file ending dropAccept hovers copy provisionally, delivers rows.csv typed ms-excel, refuses notes.txt with dragleave, and excludes folders', async () => {
  const { installPreGlueDropGuard, stopPreGlueDropGuard } = await import('./drag-in.js');
  const registered = new Map();
  const doc = {
    addEventListener(type, fn, opts) {
      registered.set(type, fn);
      opts?.signal?.addEventListener('abort', () => {
        if (registered.get(type) === fn) registered.delete(type);
      });
    },
  };
  const log = [];
  const zone = {
    localName: 'div',
    isConnected: true,
    getAttribute: (k) => (k === 'data-dropaccept' ? 'text/csv,.csv' : null),
    hasAttribute: (k) => k === 'data-dropaccept',
    closest: () => null,
    contains: (el) => el === zone,
    exactDrop: { allowed: () => true, capture: () => '1,1' },
    exactEarlyDrags: {
      allowed: () => true,
      capture: () => '1,1',
      kinds: new Map([
        ['dragenter', (e) => log.push(['enter', e.exactTypes])],
        ['dragleave', (e) => log.push(['leave', e.exactTypes])],
      ]),
    },
    parentNode: null,
  };
  installPreGlueDropGuard(doc);
  try {
    const csvFile = new File([], 'rows.csv', { type: 'application/vnd.ms-excel' });
    const txtFile = new File([], 'notes.txt', { type: 'text/plain' });
    const makeEv = (type, dt) => ({
      type,
      isTrusted: true,
      target: zone,
      clientX: 10,
      clientY: 10,
      defaultPrevented: false,
      stopped: false,
      preventDefault() { this.defaultPrevented = true; },
      stopPropagation() { this.stopped = true; },
      dataTransfer: { effectAllowed: 'copy', dropEffect: 'none', getData: () => '', ...dt },
    });

    // Protected-mode hover hides `files`: both ms-excel (.csv) and text/plain (.txt) hover as copy.
    const hoverCsv = makeEv('dragover', { types: ['Files'], items: [{ kind: 'file', type: 'application/vnd.ms-excel' }], files: [] });
    registered.get('dragenter')(makeEv('dragenter', hoverCsv.dataTransfer));
    registered.get('dragover')(hoverCsv);
    expect([hoverCsv.defaultPrevented, hoverCsv.dataTransfer.dropEffect]).toEqual([true, 'copy']);

    // Release with rows.csv delivers it and omits `.csv` from e.types.
    const dropCsv = makeEv('drop', { types: ['Files'], items: [{ kind: 'file', type: 'application/vnd.ms-excel', getAsFile: () => csvFile }], files: [csvFile] });
    registered.get('drop')(dropCsv);
    expect(dropCsv.exactDropAt?.el).toBe(zone);
    const delivered = [];
    await receive(
      dropCsv,
      async () => ({ dropped: async (_h, files) => files.map((f) => `doc:/1/${f.name}`) }),
      (...args) => { delivered.push(args); return true; },
      () => {},
      zone,
    );
    expect(delivered).toEqual([[['doc:/1/rows.csv'], '', '', ['application/vnd.ms-excel', 'files'], []]]);

    // Hover for notes.txt is also provisional copy, then drop refuses it and fires dragleave.
    log.length = 0;
    const hoverTxt = makeEv('dragover', { types: ['Files'], items: [{ kind: 'file', type: 'text/plain' }], files: [] });
    registered.get('dragenter')(makeEv('dragenter', hoverTxt.dataTransfer));
    registered.get('dragover')(hoverTxt);
    expect([hoverTxt.defaultPrevented, hoverTxt.dataTransfer.dropEffect]).toEqual([true, 'copy']);
    expect(log).toEqual([['enter', ['files', 'text/plain']]]);

    const dropTxt = makeEv('drop', { types: ['Files'], items: [{ kind: 'file', type: 'text/plain', getAsFile: () => txtFile }], files: [txtFile] });
    registered.get('drop')(dropTxt);
    expect([dropTxt.defaultPrevented, dropTxt.stopped, dropTxt.dataTransfer.dropEffect, dropTxt.exactDropAt?.el]).toEqual([true, true, 'none', null]);
    expect(log).toEqual([['enter', ['files', 'text/plain']], ['leave', ['files', 'text/plain']]]);

    // Driver probe must not read File.name (even though a synthetic DataTransfer holds the File).
    const probeItems = offerItemsOf(
      { types: ['Files'], items: [{ kind: 'file', type: '', getAsFile: () => txtFile }], files: [txtFile] },
      null,
      [{ name: 'notes.txt', isDirectory: false, mime: '', unknown: true }],
    );
    expect([probeItems[0].file_name, probeItems[0].unknown_file_name]).toEqual([null, true]);
    const dirProbe = offerItemsOf(
      { types: ['Files'], items: [{ kind: 'file', type: '' }], files: [new File([], 'data.csv')] },
      null,
      [{ name: 'data.csv', isDirectory: true, mime: '', unknown: false }],
    );
    expect([dirProbe[0].file_name, dirProbe[0].unknown_file_name]).toEqual([null, false]);

    // A folder named data.csv carries neither file_name nor unknown_file_name and is refused by `.csv`.
    const dirDt = {
      types: ['Files'],
      items: [{ kind: 'file', type: '', webkitGetAsEntry: () => ({ isDirectory: true, name: 'data.csv' }) }],
      files: [new File([], 'data.csv')],
      effectAllowed: 'copy',
    };
    expect(evaluateAt(zone, offerFromTransfer(dirDt, null, true)).verdict).toBe('forbidden');

    // Over an editable field inside a `.csv` ancestor, unseen-name hover is provisional, and notes.txt yields at drop.
    const field = { localName: 'input', isConnected: true, getAttribute: () => null, closest: (s) => (s.includes('input') ? field : null), contains: (el) => el === field, parentNode: zone };
    zone.contains = (el) => el === zone || el === field;
    const mixedHover = offerFromTransfer({ effectAllowed: 'copy', types: ['Files', 'text/plain'], items: [{ kind: 'file', type: 'text/plain' }, { kind: 'string', type: 'text/plain' }], files: [] }, null, false);
    const fieldHover = evaluateAt(field, mixedHover);
    expect([fieldHover.verdict, fieldHover.provisionalFieldClaim]).toEqual(['copy', true]);
    const mixedDrop = offerFromTransfer({ effectAllowed: 'copy', types: ['Files', 'text/plain'], items: [{ kind: 'file', type: 'text/plain', getAsFile: () => txtFile }, { kind: 'string', type: 'text/plain' }], files: [txtFile] }, null, true);
    expect(evaluateAt(field, mixedDrop).verdict).toBe('cancel');

    // Same-page lift carries file_name in filesMeta, matching `.csv` definitively during hover and release.
    began([{ href: 'https://app.example/assets/rows.csv', name: 'rows.csv', type: 'application/vnd.ms-excel' }]);
    try {
      const liftDt = { effectAllowed: 'copy', types: ['text/uri-list', 'text/plain'], items: [{ kind: 'string', type: 'text/uri-list' }, { kind: 'string', type: 'text/plain' }], files: [] };
      const liftRes = evaluateAt(field, offerFromTransfer(liftDt, undefined, false));
      expect([liftRes.verdict, liftRes.provisionalFieldClaim]).toEqual(['copy', false]);
    } finally {
      ended();
    }
  } finally {
    stopPreGlueDropGuard(doc);
  }
});
