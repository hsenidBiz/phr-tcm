  // The step observer (step_observer.rs). Declarations only: the Rust side
  // puts `const DRAIN = ...;` and the shared message rule (message_rules.js)
  // in front, and the whole thing inside one function.
  //
  // DRAIN false installs one MutationObserver on the page and on every
  // same-origin frame of it (once: a window that already has one keeps it).
  // DRAIN true hands over what each has recorded and clears it.
  //
  // What it records is TEXT THE PAGE SHOWS, nothing else. It never reads a
  // control's value (input, textarea, select, option are not entered), and
  // nothing inside a password field or an editable region (contenteditable)
  // is ever read, because what a person types there is theirs, not the
  // page's. Nothing recorded leaves the browser unless a check names it.
  const KEY = '__tcmSeen';
  const MAX_SEEN = 500;
  const MAX_SEEN_CHARS = 300;
  const MAX_FRAME_DEPTH = 5;
  const MAX_SCANNED = 1000;
  // Text nodes inside these are not page text.
  const SKIP_TEXT = { SCRIPT: 1, STYLE: 1, NOSCRIPT: 1, TEMPLATE: 1, INPUT: 1, SELECT: 1, TEXTAREA: 1, OPTION: 1 };
  const PRIVATE = '[type="password" i],[contenteditable]:not([contenteditable="false" i])';

  // Inside a password field or an editable region (or is one).
  function privateEl(el) {
    return !!(el && el.closest && el.closest(PRIVATE));
  }

  function hiddenEl(el) {
    if (el.getAttribute('hidden') !== null) return true;
    const view = el.ownerDocument.defaultView;
    return !!view && view.getComputedStyle(el).display === 'none';
  }

  // The text nodes under n that the page shows, in order. `skip` names the
  // tags that are not entered.
  function textsOf(n, skip, out) {
    for (let c = n.firstChild; c; c = c.nextSibling) {
      if (c.nodeType === 3) out.push(c.data);
      else if (c.nodeType === 1 && !skip[c.tagName] && c.getAttribute('hidden') === null && !privateEl(c)) textsOf(c, skip, out);
    }
    return out;
  }

  function note(list, keys, text) {
    const t = collapse(text).slice(0, MAX_SEEN_CHARS);
    if (t === '' || keys.has(t)) return false;
    if (list.length >= MAX_SEEN) return true;
    keys.add(t);
    list.push(t);
    return false;
  }

  function newState() {
    return { texts: [], messages: [], textKeys: new Set(), messageKeys: new Set(), truncated: false };
  }

  function addText(s, text) {
    if (note(s.texts, s.textKeys, text)) s.truncated = true;
  }

  function addMessage(s, text) {
    if (note(s.messages, s.messageKeys, text)) s.truncated = true;
  }

  // The outermost message element around (or at) el, as the message rule says.
  function messageAround(el, related) {
    let found = null;
    for (let p = el; p && p.nodeType === 1; p = p.parentElement) {
      if (isMessage(p, related)) found = p;
    }
    return found;
  }

  function recordNode(s, node) {
    const doc = node.ownerDocument;
    if (!doc) return;
    if (node.nodeType === 3) {
      const parent = node.parentElement;
      if (!parent || SKIP_TEXT[parent.tagName] || privateEl(parent)) return;
      addText(s, node.data);
      const m = messageAround(parent, relatedTo(doc));
      if (m && !privateEl(m) && !hiddenEl(m)) addMessage(s, textsOf(m, SKIP_TAGS, []).join(' '));
      return;
    }
    if (node.nodeType !== 1 || SKIP_TEXT[node.tagName] || privateEl(node) || hiddenEl(node)) return;
    const parts = textsOf(node, SKIP_TEXT, []);
    parts.forEach((p) => addText(s, p));
    if (parts.length > 1) addText(s, parts.join(' '));
    const related = relatedTo(doc);
    const taken = [];
    const all = [node].concat(Array.from(node.querySelectorAll('*')).slice(0, MAX_SCANNED));
    all.forEach((el) => {
      if (taken.some((t) => t.contains(el)) || !isMessage(el, related) || hiddenEl(el)) return;
      taken.push(el);
      addMessage(s, textsOf(el, SKIP_TAGS, []).join(' '));
    });
    // Added inside a message that was already there (a toast stack that
    // gains a toast): the new node's own text is the message.
    if (taken.length === 0 && node.parentElement) {
      const m = messageAround(node.parentElement, related);
      if (m && !privateEl(m) && !hiddenEl(m)) addMessage(s, parts.join(' '));
    }
  }

  function handle(s, records) {
    try {
      records.forEach((r) => {
        if (r.type === 'characterData') recordNode(s, r.target);
        else r.addedNodes.forEach((n) => recordNode(s, n));
      });
    } catch (e) {
      // The page is never the observer's problem.
    }
  }

  function documents(doc, depth, out) {
    out.push(doc);
    if (depth >= MAX_FRAME_DEPTH) return;
    doc.querySelectorAll('iframe,frame').forEach((f) => {
      let inner = null;
      try {
        inner = f.contentDocument;
      } catch (e) {
        inner = null;
      }
      if (inner && inner.documentElement) documents(inner, depth + 1, out);
    });
  }

  const docs = [];
  documents(document, 0, docs);

  if (!DRAIN) {
    docs.forEach((doc) => {
      const win = doc.defaultView;
      if (!win || win[KEY]) return;
      const s = newState();
      const observer = new win.MutationObserver((records) => handle(s, records));
      observer.observe(doc, { childList: true, subtree: true, characterData: true });
      Object.defineProperty(win, KEY, { value: { state: s, observer }, enumerable: false, configurable: true });
    });
    return true;
  }

  const out = { texts: [], messages: [], truncated: false };
  docs.forEach((doc) => {
    const win = doc.defaultView;
    const held = win && win[KEY];
    if (!held) return;
    handle(held.state, held.observer.takeRecords());
    const s = held.state;
    s.texts.forEach((t) => out.texts.length < MAX_SEEN ? out.texts.push(t) : (out.truncated = true));
    s.messages.forEach((t) => out.messages.length < MAX_SEEN ? out.messages.push(t) : (out.truncated = true));
    if (s.truncated) out.truncated = true;
    s.texts.length = 0;
    s.messages.length = 0;
    s.textKeys.clear();
    s.messageKeys.clear();
    s.truncated = false;
  });
  return out;
