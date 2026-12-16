const links = [...document.querySelectorAll(".bottom-nav a")];
const dock = document.querySelector(".dock");
const masthead = document.querySelector(".guest-masthead");
const root = document.documentElement;
const nextTitle = document.getElementById("next-title");
const nextWindow = nextTitle.parentElement;
const nextText = document.createRange();

function updateUpNext() {
    nextText.selectNodeContents(nextTitle);
    const width = nextWindow.clientWidth;
    const distance = Math.ceil(nextText.getBoundingClientRect().width) - width;
    const overflow = width > 0 && distance > 1;
    nextWindow.toggleAttribute("data-scroll", overflow);
    if (overflow) {
        nextWindow.style.setProperty("--scroll-distance", `${distance}px`);
        nextWindow.style.setProperty("--scroll-duration", `${Math.max(5, 3 + distance / 25)}s`);
    }
}

new ResizeObserver(updateUpNext).observe(nextWindow);
new MutationObserver(() => {
    updateUpNext();
    for (const animation of nextTitle.getAnimations()) animation.currentTime = 0;
}).observe(nextTitle, { childList: true });

function showPage(moveFocus) {
    const active = links.find(link => link.hash === location.hash) ?? links[0];
    for (const link of links) {
        document.getElementById(link.hash.slice(1)).hidden = link !== active;
        if (link === active) link.setAttribute("aria-current", "page");
        else link.removeAttribute("aria-current");
    }
    if (moveFocus) {
        window.scrollTo(0, 0);
        document.getElementById(active.hash.slice(1)).querySelector("h1").focus({ preventScroll: true });
    }
}

const chromeSize = new ResizeObserver(() => {
    root.style.setProperty("--dock-height", `${dock.offsetHeight}px`);
    root.style.setProperty("--masthead-height", `${masthead.offsetHeight}px`);
});
chromeSize.observe(dock);
chromeSize.observe(masthead);

const viewport = window.visualViewport;
function positionDock() {
    const inset = viewport.scale === 1
        ? Math.max(0, root.clientHeight - viewport.height - viewport.offsetTop)
        : 0;
    root.style.setProperty("--viewport-inset", `${inset}px`);
}
viewport?.addEventListener("resize", positionDock);
viewport?.addEventListener("scroll", positionDock);

window.addEventListener("hashchange", () => showPage(true));
showPage(false);
