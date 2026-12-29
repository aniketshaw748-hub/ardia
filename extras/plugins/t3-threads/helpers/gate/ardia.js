// Runs before T3's own code. LOOK is look.json, put in by gate.py.
(() => {
  // Ardia's look, in light and dark as Ardia itself is. Written on every load, so nothing else can leave a theme behind.
  document.documentElement.dataset.ardia = "";
  const keep = localStorage;
  let themes = [];
  try {
    themes = JSON.parse(keep.getItem("t3code:themes:v1") ?? "[]").filter((t) => t.id !== LOOK.id);
  } catch {}
  keep.setItem("t3code:themes:v1", JSON.stringify([...themes, LOOK]));
  keep.setItem("t3code:theme", LOOK.id);
  keep.setItem("t3code:theme-appearance-mode", "system");
  keep.removeItem("t3code:theme-halves:v1");

  // Ardia's sidebar uses `openThread` to switch the chat without loading the page again.
  const wanted = sessionStorage.getItem("ardia-to");
  if (wanted && location.pathname !== "/pair") {
    sessionStorage.removeItem("ardia-to");
    if (location.pathname !== wanted) history.replaceState(null, "", wanted);
  }
  // "/#search" is T3's search box: threads (settled ones too), projects, commands, settings.
  const SEARCH = "/#search";
  if (location.pathname !== "/pair" && location.hash === "#search") {
    history.replaceState(null, "", location.pathname);
    const until = Date.now() + 15000;
    const ask = setInterval(() => (window.ardiaSearch?.() || Date.now() > until) && clearInterval(ask), 100);
  }
  window.openThread = (path) => {
    if (location.pathname === "/pair" || !document.querySelector("#root")?.childElementCount) return false;
    if (path === SEARCH) return window.ardiaSearch?.() ?? false;
    if (location.pathname !== path) {
      history.pushState(null, "", path);
      dispatchEvent(new PopStateEvent("popstate", { state: null }));
    }
    return true;
  };
  // With the stock Ardia's sidebar hidden, its window buttons sit on the page's top right corner. T3 can make room for that.
  // Our own build keeps them out of the way (OWN_ARDIA, put in by gate.py).
  const corner = () => document.documentElement.classList.toggle("wco", !OWN_ARDIA && innerWidth >= screen.availWidth - 24);
  addEventListener("resize", corner);
  new MutationObserver(corner).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] }); // T3 clears it once
  corner();
  // The tab is named after the thread and nothing else.
  const plain = () => {
    const name = document.title.replace(/ - T3 Code.*$/, "").replace(/^No project \/ /, "");
    const next = !name || name.startsWith("T3 Code") ? "New thread" : name;
    if (next !== document.title) document.title = next;
  };
  addEventListener("DOMContentLoaded", () => {
    const title = document.querySelector("title");
    if (title) new MutationObserver(plain).observe(title, { childList: true, characterData: true, subtree: true });
    plain();
  });
})();
