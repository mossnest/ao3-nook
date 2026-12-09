// Appearance settings: theme, width, and line spacing.
// They are saved in this browser and apply to every page. The values are set as
// data-* attributes on <html> and style.css does the rest.
// It also focuses Search on `/`, and turns pages and chapters with the arrow keys.
(() => {
  const KEY = "ao3-nook-appearance";
  const defaults = { theme: "paper", width: "1", spacing: "1" };
  const allowed = {
    theme: new Set(["paper", "white", "sepia", "ao3", "night"]),
    width: new Set(["0", "1", "2"]),
    spacing: new Set(["0", "1", "2"]),
  };
  const root = document.documentElement;

  const readSaved = () => {
    try {
      const parsed = JSON.parse(localStorage.getItem(KEY));
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch {
      return {};
    }
  };

  // Keep only known, valid values; anything else falls back to the default.
  const saved = readSaved();
  let settings = Object.fromEntries(
    Object.entries(defaults).map(([name, fallback]) => [
      name,
      allowed[name].has(saved[name]) ? saved[name] : fallback,
    ]),
  );

  const apply = () => {
    for (const [name, value] of Object.entries(settings)) {
      root.dataset[name] = value;
    }
  };
  apply(); // Runs before the page is drawn, so the theme does not flash.

  document.addEventListener("DOMContentLoaded", () => {
    const themeButtons = document.querySelectorAll("[data-theme-choice]");
    const sliders = document.querySelectorAll("input[data-setting]");

    const show = () => {
      for (const button of themeButtons) {
        button.setAttribute("aria-pressed", String(button.dataset.themeChoice === settings.theme));
      }
      for (const slider of sliders) {
        slider.value = settings[slider.dataset.setting];
      }
    };

    const change = (changes) => {
      settings = { ...settings, ...changes };
      try {
        localStorage.setItem(KEY, JSON.stringify(settings));
      } catch {
        // Storage can be disabled or full; still apply for this page view.
      }
      apply();
      show();
    };

    for (const button of themeButtons) {
      button.addEventListener("click", () => change({ theme: button.dataset.themeChoice }));
    }
    for (const slider of sliders) {
      slider.addEventListener("input", () => change({ [slider.dataset.setting]: slider.value }));
    }
    document.querySelector(".appearance .reset").addEventListener("click", () => change(defaults));

    // Close the panel when clicking elsewhere.
    const panel = document.querySelector(".appearance");
    document.addEventListener("click", (event) => {
      if (!panel.contains(event.target)) panel.open = false;
    });

    show();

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
