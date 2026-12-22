// Picking a theme in the Appearance panel saves it and switches without a reload.
// Without this script the form posts and the page comes back.
// It also focuses Search on `/`, and turns pages and chapters with the arrow keys.
(() => {
  document.addEventListener("DOMContentLoaded", () => {
    const themes = document.querySelector("form.themes");
    themes?.addEventListener("submit", async (event) => {
      event.preventDefault();
      const choice = event.submitter;
      const response = await fetch(themes.action, {
        method: "POST",
        body: new URLSearchParams({ name: choice.value }),
        redirect: "manual",
      });
      if (response.type !== "opaqueredirect" && !response.ok) return;
      // The old theme stays until the new one has loaded, so nothing flashes.
      const old = document.querySelector('link[href^="/theme.css"]');
      const link = old.cloneNode();
      link.href = `/theme.css?${Date.now()}`;
      link.addEventListener("load", () => old.remove());
      old.after(link);
      for (const button of themes.querySelectorAll("button")) {
        button.setAttribute("aria-pressed", String(button === choice));
      }
    });

    // Close the panel when clicking elsewhere.
    const panel = document.querySelector(".appearance");
    document.addEventListener("click", (event) => {
      if (!panel.contains(event.target)) panel.open = false;
    });

    // The index request can take a while. Say so until the result comes back.
    document.querySelector("form.index")?.addEventListener("submit", (event) => {
      const button = event.currentTarget.querySelector("button");
      button.disabled = true;
      button.textContent = "Indexing…";
    });
  });

  // `/` focuses Search. ← and → follow the pager, or the chapter links, when not editing a field.
  document.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const target = event.target;
    if (target instanceof Element && (target.matches("input, select, textarea") || target.isContentEditable)) {
      return;
    }
    if (event.key === "/") {
      const search = document.querySelector('input[type="search"]');
      if (!search) return;
      event.preventDefault();
      search.focus();
      search.select();
      return;
    }
    const rel = event.key === "ArrowLeft" ? "prev" : event.key === "ArrowRight" ? "next" : "";
    if (!rel) return;
    const link = document.querySelector(`.pager a[rel="${rel}"], .chapter-nav a[rel="${rel}"]`);
    if (!link) return;
    event.preventDefault();
    location.assign(link.href);
  });
})();
