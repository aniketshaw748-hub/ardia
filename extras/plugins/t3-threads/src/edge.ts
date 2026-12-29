import { call } from "ardia/browser";
import { readText, stat } from "ardia/fs";
import { active } from "ardia/tabs";

// A hidden sidebar should slide out when the mouse touches the window's edge. On Windows, Ardia forgets after a launch to cut
// the edge out of the page's window, so the page swallows the mouse (ardia-browser/ardia#11949, open on 28 Dec 2026). It cuts
// it as soon as the sidebar is shown and hidden once, and it stays cut. So that is done here, 50 ms apart: Ardia has to draw once in between.
// Our own build has it fixed (fork/, own-build.txt); after an Ardia update this is needed again until the next own build.
const APP = "~/AppData/Local/Programs/Ardia";
const own = async () => {
  const size = Number((await readText(`${APP}/own-build.txt`)).split(" ")[0]);
  return size > 0 && size === (await stat(`${APP}/ArdiaApp.dll`)).size;
};
async function nudge() {
  if (await own().catch(() => false)) return;
  const { autoHideTabs } = await call("settings.get", { keys: ["autoHideTabs"] });
  if (!autoHideTabs) return;
  try {
    await call("settings.set", { values: { autoHideTabs: false } });
    await new Promise((done) => setTimeout(done, 50));
  } finally {
    await call("settings.set", { values: { autoHideTabs: true } });
  }
}
// Once, when the first page has loaded; after ten seconds in any case.
let tries = 0;
const waiting = setInterval(() => {
  const tab: any = active();
  if (++tries < 40 && (!tab?.url || tab.loading)) return;
  clearInterval(waiting);
  nudge().catch((error: unknown) => console.log("sidebar edge:", String(error)));
}, 250);
