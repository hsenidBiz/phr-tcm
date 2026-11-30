  // The message rule, shared with the step observer (step_observer.rs): which
  // elements are a page's messages. Written once so the two never disagree.
  const MESSAGE_CLASS = /toast|alert|notif|snackbar|swal|bootbox|invalid|error|feedback|validation|message/i;
  const SKIP_TAGS = { SCRIPT: 1, STYLE: 1, NOSCRIPT: 1, TEMPLATE: 1, INPUT: 1, SELECT: 1, TEXTAREA: 1, OPTION: 1, BUTTON: 1 };

  const collapse = (s) => String(s || '').replace(/\s+/g, ' ').trim();
  const classOf = (el) => (typeof el.className === 'string' ? el.className : el.getAttribute('class') || '');

  // What an invalid field points at as its message: the element its
  // aria-describedby names, and the element right after it.
  function relatedTo(doc) {
    const out = new Set();
    doc.querySelectorAll('[aria-invalid="true"]').forEach((f) => {
      (f.getAttribute('aria-describedby') || '').split(/\s+/).forEach((id) => {
        const t = id ? doc.getElementById(id) : null;
        if (t) out.add(t);
      });
      const next = f.nextElementSibling;
      if (next && !SKIP_TAGS[next.tagName] && next.tagName !== 'LABEL' && collapse(next.textContent) !== '') out.add(next);
    });
    return out;
  }

  function isMessage(el, related) {
    if (SKIP_TAGS[el.tagName] || el === el.ownerDocument.body || el === el.ownerDocument.documentElement) return false;
    const live = el.getAttribute('aria-live');
    return (
      el.matches('[role="alert"],[role="status"]') ||
      (live !== null && live !== 'off') ||
      MESSAGE_CLASS.test(classOf(el)) ||
      related.has(el)
    );
  }

  // Hidden by what the page itself says, so it reads the same in a browser
  // and in a document with no layout: the hidden attribute, display none,
  // or - on the element itself, since it is inherited - visibility hidden
  // (an ASP.NET validator that is not showing, for one). `withOpacity` also
  // counts opacity 0: the page-message reader does (a toast waiting in the
  // markup to fade in is not shown yet); the step observer does not, so a
  // toast that fades in is recorded and the live re-read catches it once it
  // is visible. A fixed element has no offsetParent and is still on screen,
  // which is why offsetParent is not asked.
  function hiddenSelf(el, view, withVisibility, withOpacity) {
    if (el.getAttribute('hidden') !== null) return true;
    const cs = view.getComputedStyle(el);
    if (cs.display === 'none' || (withOpacity && parseFloat(cs.opacity) === 0)) return true;
    return withVisibility && (cs.visibility === 'hidden' || cs.visibility === 'collapse');
  }
