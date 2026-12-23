// Picking a theme in the Appearance panel saves it and switches without a reload.
// Without this script the form posts and the page comes back. The theme editor's
// preview follows the form.
// It also focuses Search on `/`, turns pages and chapters with the arrow keys,
// and remembers where you stopped reading each work.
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

    // The theme editor's preview follows the form as you type. Saving is still the form's.
    const preview = document.querySelector(".preview");
    document.querySelector("form.theme-form")?.addEventListener("input", (event) => {
      const input = event.target;
      const name = input.dataset.var;
      if (!name) return;
      let value = input.value;
      if (input.type === "checkbox") {
        value = input.checked ? "justify" : "start";
      } else if (input.type === "number") {
        if (value === "") return;
        value = `${Number(value) * Number(input.dataset.scale)}${input.dataset.unit}`;
      } else if (name === "--font") {
        const known = document.querySelector(`#fonts option[value="${CSS.escape(value)}"]`);
        value = known ? known.dataset.stack : `"${value.replace(/["\\]/g, "")}", ${input.dataset.fallback}`;
      }
      preview.style.setProperty(name, value);
    });

    // A theme copied as TOML is selected at once, ready to copy.
    document.querySelector(".as-toml textarea")?.addEventListener("focus", (event) => event.target.select());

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

    const reader = document.querySelector("article.reader");
    if (reader) resume(reader);
  });

  // Each work remembers, in this browser, the chapter and how far into its text
  // you read. The key is the AO3 work ID, which `reset` does not change.
  function resume(reader) {
    const key = `ao3-nook:read:${reader.dataset.work}`;
    const chapter = Number(reader.dataset.chapter);
    const content = reader.querySelector(".reader-content");
    const top = () => content.getBoundingClientRect().top + scrollY;
    let saved = null;
    try {
      saved = JSON.parse(localStorage.getItem(key));
    } catch {}

    // A reload or Back already restores the scroll, and a link to an anchor has its own place.
    const navigation = performance.getEntriesByType("navigation")[0];
    const fresh = navigation?.type === "navigate" && !location.hash;
    if (saved?.chapter === chapter && fresh) {
      scrollTo(0, top() + saved.at * content.offsetHeight);
    } else if (saved && saved.chapter > 1 && chapter === 1) {
      const name = reader.querySelectorAll(".chapter-list li a")[saved.chapter - 1]?.textContent;
      const link = document.createElement("a");
      link.href = `/works/${location.pathname.split("/")[2]}/${saved.chapter}`;
      link.textContent = `Continue from ${name || `Chapter ${saved.chapter}`} →`;
      const note = document.createElement("p");
      note.className = "continue";
      note.append(link);
      reader.prepend(note);
    }

    // Only once the text is reached, so a glance at the first chapter's header
    // does not replace a place further on.
    let timer;
    const save = () => {
      const at = (scrollY - top()) / content.offsetHeight;
      if (at <= 0) return;
      localStorage.setItem(key, JSON.stringify({ chapter, at: Math.min(at, 1) }));
    };
    addEventListener("scroll", () => {
      clearTimeout(timer);
      timer = setTimeout(save, 300);
    });
    addEventListener("pagehide", save);
  }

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
