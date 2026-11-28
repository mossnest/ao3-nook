// Appearance settings: theme, text size, width, and line spacing.
// They are saved in this browser and apply to every page. The values are set as
// data-* attributes on <html> and style.css does the rest.
// It also adds the chapter list to the reader, and `/` focuses Search.
(() => {
  const KEY = "ao3-nook-appearance";
  const defaults = { theme: "paper", size: "1", width: "1", spacing: "1" };
  const root = document.documentElement;

  let settings = { ...defaults, ...JSON.parse(localStorage.getItem(KEY)) };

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
      localStorage.setItem(KEY, JSON.stringify(settings));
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

    // A work with several chapters gets a list of them above the text, and a
    // link back to it below.
    const content = document.querySelector(".reader-content");
    const headings = content ? content.querySelectorAll("h2.heading") : [];
    if (headings.length >= 2) {
      const list = document.createElement("ol");
      headings.forEach((heading, index) => {
        heading.id = `nook-chapter-${index + 1}`;
        const link = document.createElement("a");
        link.href = `#${heading.id}`;
        link.textContent = heading.textContent;
        const item = document.createElement("li");
        item.append(link);
        list.append(item);
      });
      const summary = document.createElement("summary");
      summary.textContent = `Chapters (${headings.length})`;
      const chapters = document.createElement("details");
      chapters.className = "chapter-list";
      chapters.append(summary, list);

      const back = document.createElement("a");
      back.href = "#";
      back.textContent = "Back to top";
      const footer = document.createElement("p");
      footer.className = "back-to-top";
      footer.append(back);

      content.before(chapters);
      content.after(footer);
    }

    // The index request can take a while. Say so until the result comes back.
    document.querySelector("form.index")?.addEventListener("submit", (event) => {
      const button = event.currentTarget.querySelector("button");
      button.disabled = true;
      button.textContent = "Indexing…";
    });
  });

  // `/` focuses Search. ← and → follow the pager when not editing a field.
  document.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.target.matches("input, select, textarea")) return;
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
    const link = document.querySelector(`.pager a[rel="${rel}"]`);
    if (!link) return;
    event.preventDefault();
    location.assign(link.href);
  });
})();
