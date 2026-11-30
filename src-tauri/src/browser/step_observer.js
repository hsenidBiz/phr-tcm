  // The step observer (step_observer.rs). Declarations only: the Rust side
  // puts `const DRAIN = ...; const STOP = ...;` and the shared message rule
  // (message_rules.js) in front, and the whole thing inside one function.
  //
  // Neither flag: install one MutationObserver on the page and on every
  // same-origin frame of it (once: a window that already has one keeps it).
  // DRAIN: hand over what each has recorded and clear it. STOP: disconnect
  // every observer and forget it.
  //
  // What it records is TEXT THE PAGE SHOWS, nothing else. It never reads a
  // control's value (input, textarea, select, option are not entered), and
  // nothing inside a password field or an editable region (contenteditable)
  // is ever read, because what a person types there is theirs, not the
  // page's. The one exception is the label of a button drawn by an input
  // (type submit, button or reset): its value attribute is the words on the
  // button, not data anyone entered. Nothing recorded leaves the browser
  // unless a check names it.
  //
  // The runner also seeds this script into every new document of the step,
  // so the observer is there before the page's own scripts run; on pagehide
  // the record is flushed to the runner through a binding, so what a
  // document showed before it was replaced is not lost.
  const KEY = '__tcmSeen';
  const BINDING = '__tcmSeenFlush';
  const MAX_SEEN = 500;
  const MAX_SEEN_CHARS = 300;
  const MAX_FRAME_DEPTH = 5;
  const MAX_SCANNED = 1000;
  const MAX_CLIMB = 8;
  // Text nodes inside these are not page text.
  const SKIP_TEXT = { SCRIPT: 1, STYLE: 1, NOSCRIPT: 1, TEMPLATE: 1, INPUT: 1, SELECT: 1, TEXTAREA: 1, OPTION: 1 };
  const PRIVATE = '[type="password" i],[contenteditable]:not([contenteditable="false" i])';
  const FIELDS = 'input:not([type="hidden" i]):not([type="button" i]):not([type="submit" i]):not([type="reset" i]),select,textarea';

  // Inside a password field or an editable region (or is one).
  function privateEl(el) {
    return !!(el && el.closest && el.closest(PRIVATE));
  }

  // The shared rule (message_rules.js) with visibility hidden on the element
  // itself counted and opacity 0 not: a message the page keeps in the
  // markup with visibility hidden is not shown, a toast fading in is.
  // Visibility is inherited, so it is asked of the element itself only.
  function hiddenEl(el, withVisibility) {
    const view = el.ownerDocument.defaultView;
    return !!view && hiddenSelf(el, view, withVisibility, false);
  }

  // Hidden itself or by anything around it: where a change starts, the
  // whole way up is asked (the walk below it asks each child once).
  function hiddenWithin(el) {
    for (let p = el; p && p.nodeType === 1; p = p.parentElement) {
      if (hiddenEl(p, p === el)) return true;
    }
    return false;
  }

  // The words on a button an input draws (submit, button, reset), or null.
  function buttonLabel(el) {
    if (el.tagName !== 'INPUT' || !/^(submit|button|reset)$/i.test(el.getAttribute('type') || '')) return null;
    return el.getAttribute('value');
  }

  // The text nodes under n that the page shows, in order, and the labels of
  // the buttons among them. `skip` names the tags that are not entered; the
  // walk looks at no more than MAX_SCANNED nodes.
  function textsOf(n, skip, out, budget) {
    const left = budget || { n: MAX_SCANNED };
    for (let c = n.firstChild; c && left.n > 0; c = c.nextSibling) {
      left.n--;
      if (c.nodeType === 3) out.push(c.data);
      else if (c.nodeType === 1 && !privateEl(c) && !hiddenEl(c, true)) {
        const label = skip === SKIP_TEXT ? buttonLabel(c) : null;
        if (label !== null) out.push(label);
        else if (!skip[c.tagName]) textsOf(c, skip, out, left);
      }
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

  // A wrapper is not a message: a form, or anything that holds a field (a
  // form group, a needs-validation form). Its words are its fields' and
  // labels', and only a message inside it speaks.
  function wrapper(el) {
    return el.tagName === 'FORM' || el.querySelector(FIELDS) !== null;
  }

  // The innermost message element at or around el, as the message rule says,
  // within a few levels.
  function messageAround(el, related) {
    let p = el;
    for (let i = 0; p && p.nodeType === 1 && i < MAX_CLIMB; i++, p = p.parentElement) {
      if (isMessage(p, related) && !wrapper(p)) return p;
    }
    return null;
  }

  function recordNode(s, node) {
    const doc = node.ownerDocument;
    if (!doc) return;
    if (node.nodeType === 3) {
      const parent = node.parentElement;
      if (!parent || SKIP_TEXT[parent.tagName] || privateEl(parent) || hiddenWithin(parent)) return;
      addText(s, node.data);
      const m = messageAround(parent, relatedTo(doc));
      if (m && !privateEl(m) && !hiddenWithin(m)) addMessage(s, textsOf(m, SKIP_TAGS, []).join(' '));
      return;
    }
    if (node.nodeType !== 1 || privateEl(node) || hiddenWithin(node)) return;
    const own = buttonLabel(node);
    if (own !== null) {
      addText(s, own);
      return;
    }
    if (SKIP_TEXT[node.tagName]) return;
    const parts = textsOf(node, SKIP_TEXT, []);
    parts.forEach((p) => addText(s, p));
    if (parts.length > 1) addText(s, parts.join(' '));
    const related = relatedTo(doc);
    const taken = [];
    const all = [node].concat(Array.from(node.querySelectorAll('*')).slice(0, MAX_SCANNED));
    all.forEach((el) => {
      if (taken.some((t) => t.contains(el)) || !isMessage(el, related) || wrapper(el) || hiddenWithin(el)) return;
      taken.push(el);
      addMessage(s, textsOf(el, SKIP_TAGS, []).join(' '));
    });
    // Added inside a message that was already there (a toast stack that
    // gains a toast): the new node's own text is the message.
    if (taken.length === 0 && node.parentElement) {
      const m = messageAround(node.parentElement, related);
      if (m && !privateEl(m) && !hiddenWithin(m)) addMessage(s, parts.join(' '));
    }
  }

  function handle(s, records) {
    try {
      records.forEach((r) => {
        if (r.type === 'characterData') recordNode(s, r.target);
        else if (r.type === 'attributes') {
          const label = r.target.nodeType === 1 && !privateEl(r.target) && !hiddenWithin(r.target) ? buttonLabel(r.target) : null;
          if (label !== null) addText(s, label);
        } else r.addedNodes.forEach((n) => recordNode(s, n));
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

  // What the state holds, as the payload the runner reads; the state forgets it.
  function take(s) {
    const out = { texts: s.texts.slice(), messages: s.messages.slice(), truncated: s.truncated };
    s.texts.length = 0;
    s.messages.length = 0;
    s.textKeys.clear();
    s.messageKeys.clear();
    s.truncated = false;
    return out;
  }

  // The window is going away: what its observer holds goes to the runner.
  function flush(win, held) {
    try {
      handle(held.state, held.observer.takeRecords());
      const payload = take(held.state);
      if (typeof win[BINDING] === 'function' && (payload.texts.length > 0 || payload.messages.length > 0)) {
        win[BINDING](JSON.stringify(payload));
      }
    } catch (e) {
      // Nothing to flush to.
    }
  }

  const docs = [];
  documents(document, 0, docs);

  if (STOP) {
    docs.forEach((doc) => {
      const win = doc.defaultView;
      const held = win && win[KEY];
      if (!held) return;
      held.observer.disconnect();
      // What it still holds is the step's, not the next one's; and the
      // window must not flush it later through a binding a later step adds.
      take(held.state);
      win.removeEventListener('pagehide', held.onHide);
      delete win[KEY];
    });
    return true;
  }

  if (!DRAIN) {
    docs.forEach((doc) => {
      const win = doc.defaultView;
      if (!win || win[KEY]) return;
      const s = newState();
      const observer = new win.MutationObserver((records) => handle(s, records));
      observer.observe(doc, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ['value'] });
      const held = { state: s, observer, onHide: null };
      held.onHide = () => flush(win, held);
      Object.defineProperty(win, KEY, { value: held, enumerable: false, configurable: true });
      win.addEventListener('pagehide', held.onHide);
    });
    return true;
  }

  const out = { texts: [], messages: [], truncated: false };
  docs.forEach((doc) => {
    const win = doc.defaultView;
    const held = win && win[KEY];
    if (!held) return;
    handle(held.state, held.observer.takeRecords());
    const got = take(held.state);
    got.texts.forEach((t) => (out.texts.length < MAX_SEEN ? out.texts.push(t) : (out.truncated = true)));
    got.messages.forEach((t) => (out.messages.length < MAX_SEEN ? out.messages.push(t) : (out.truncated = true)));
    if (got.truncated) out.truncated = true;
  });
  return out;
