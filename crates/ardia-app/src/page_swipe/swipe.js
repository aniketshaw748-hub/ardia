var back = GOES_BACK, own = false, over = document.querySelectorAll(":hover");
for (var el = over[over.length - 1]; el && !own; el = el.parentElement) {
  var look = getComputedStyle(el), root = el === document.scrollingElement || el === document.body, wide = el.scrollWidth > el.clientWidth + 1;
  if (look.overscrollBehaviorX !== "auto" && (root || wide)) own = true;
  if (wide && (root ? look.overflowX !== "hidden" && look.overflowX !== "clip" : /auto|scroll/.test(look.overflowX)) && (back ? el.scrollLeft > 1 : el.scrollLeft + el.clientWidth < el.scrollWidth - 1)) own = true;
}
if (own) post("result", JSON.stringify({ own: true }));
else {
  var said = false;
  var say = function (own) { if (said) return; said = true; removeEventListener("wheel", first, true); post("result", JSON.stringify({ own: own })) };
  var first = function (e) { setTimeout(function () { say(e.defaultPrevented) }, 0) };
  addEventListener("wheel", first, { capture: true, passive: true });
  setTimeout(function () { say(false) }, 70);
}
