var out = { born: performance.timeOrigin, to: null };
var over = document.querySelectorAll("a[href]:hover"), link = over[over.length - 1];
if (link && !link.hasAttribute("download")) {
  try {
    var to = new URL(link.href, document.baseURI);
    var inner = to.hostname === location.hostname && /^\/(url|l\/|link|redirect|away)/.test(to.pathname) && (to.searchParams.get("q") || to.searchParams.get("url") || to.searchParams.get("uddg"));
    if (inner) to = new URL(inner);
    if (!/[.](zip|7z|rar|gz|tgz|xz|exe|msi|msix|dmg|pkg|iso|apk|deb|rpm|docx?|xlsx?|pptx?|csv|mp3|wav)$/i.test(to.pathname)) out.to = to.href;
  } catch (e) {}
}
post("result", JSON.stringify(out));
