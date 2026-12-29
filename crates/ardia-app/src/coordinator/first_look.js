var painted = performance.getEntriesByType("paint").some(function (e) { return e.name === "first-contentful-paint" });
// A PDF or a picture never says that it has painted. A page of text that has loaded and shows nothing is often only on its way to another one.
if (!painted && document.readyState === "complete") { var nav = performance.getEntriesByType("navigation")[0]; painted = document.contentType !== "text/html" || performance.now() - (nav ? nav.domComplete : 0) > 1200 }
var solid = function (el) { for (; el; el = el.parentElement) { var c = getComputedStyle(el).backgroundColor; if (c && !/^rgba\(.*, 0\)$|^transparent$/.test(c)) return c } return "" };
var out = { at: location.href, born: performance.timeOrigin, painted: painted, wide: innerWidth, page: document.body ? solid(document.body) : "", corner: solid(document.elementFromPoint(innerWidth - 60, 12)) || solid(document.body), full: document.readyState === "complete" || (painted && document.body.innerText.length > 500), box: null };
var field = Array.prototype.find.call(document.querySelectorAll("textarea[name=q],input[name=q],input[type=search]"), function (e) { var r = e.getBoundingClientRect(); return r.width > 120 && r.height > 8 && r.top >= 0 && r.top < innerHeight / 2 });
if (field) {
  var inner = field.getBoundingClientRect(), look = getComputedStyle(field), shell = field, best = null;
  for (var n = 0; shell && n < 9 && shell !== document.body; n++, shell = shell.parentElement) { var r = shell.getBoundingClientRect(), s = getComputedStyle(shell); if (r.height > 90) break; if (parseFloat(s.borderTopLeftRadius) >= 6 && r.width >= inner.width) best = [r, s] }
  if (best) out.box = { x: best[0].left, y: best[0].top, w: best[0].width, h: best[0].height, round: Math.min(parseFloat(best[1].borderTopLeftRadius), best[0].height / 2), fill: solid(field), ink: look.color, font: parseFloat(look.fontSize), text: inner.left + parseFloat(look.paddingLeft) + parseFloat(look.borderLeftWidth), line: inner.top + inner.height / 2 }
}
post("result", JSON.stringify(out));
