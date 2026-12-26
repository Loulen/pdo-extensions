// Added by Room at the head of each page Claude shows, before anything of it.
(() => {
  // No policy of `src/page.rs` stops WebRTC in every browser: the page goes
  // without. A frame within it would have it anew.
  for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection", "mozRTCPeerConnection"]) delete window[name];
  const FRAMES = "iframe, frame, object, embed";
  new MutationObserver((changes) => {
    for (const node of changes.flatMap(({ addedNodes }) => [...addedNodes])) {
      if (node.matches?.(FRAMES)) node.remove();
      else node.querySelectorAll?.(FRAMES).forEach((frame) => frame.remove());
    }
  }).observe(document, { childList: true, subtree: true });

  // The page is isolated: PDO cannot read its scroll position, so this script
  // gives it, and takes it back when the page comes again, corrected.
  // PDO's page is two frames up; in a tab of its own, nobody listens.
  const pdo = parent.parent;
  const say = (message) => pdo.postMessage(message, "*");

  // An element is named by its place among its siblings, from the root.
  const placeOf = (element) => {
    const place = [];
    for (; element.parentElement; element = element.parentElement) place.unshift([...element.parentElement.children].indexOf(element));
    return place.join(" ");
  };
  const elementAt = (place) => place.split(" ").filter(Boolean).reduce((element, index) => element?.children[index], document.documentElement);

  const scrolls = {};
  let telling;
  addEventListener(
    "scroll",
    ({ target }) => {
      const element = target === document ? (document.scrollingElement ?? document.documentElement) : target;
      scrolls[placeOf(element)] = [element.scrollLeft, element.scrollTop];
      telling ??= setTimeout(() => {
        telling = undefined;
        say({ pdoRoom: "scroll", scrolls });
      }, 50);
    },
    true,
  );

  // Until the page has its height, or someone moves it.
  let wanted = {};
  const restore = () => {
    for (const [place, [left, top]] of Object.entries(wanted)) elementAt(place)?.scrollTo({ left, top, behavior: "instant" });
  };
  const leave = () => (wanted = {});
  for (const gesture of ["wheel", "touchmove", "keydown", "pointerdown"]) addEventListener(gesture, leave, { capture: true, passive: true });
  addEventListener("message", ({ source, data }) => {
    if (source !== pdo || data?.pdoRoom !== "scroll") return;
    wanted = data.scrolls;
    restore();
  });
  addEventListener("DOMContentLoaded", () => {
    new ResizeObserver(restore).observe(document.documentElement);
    say({ pdoRoom: "ready" });
  });
  addEventListener("load", () => {
    setTimeout(restore);
    setTimeout(leave, 2000);
  });

  // A link has nowhere to go: followed, it would leave a blank frame. One to a
  // place of the page would too, its address being that of the frame around.
  addEventListener("click", (event) => {
    const href = event.target.closest?.("a[href], area[href]")?.getAttribute("href").trim();
    if (!href || event.defaultPrevented || /^javascript:/i.test(href)) return;
    event.preventDefault();
    if (href.startsWith("#")) location.hash = href;
  });
})();
