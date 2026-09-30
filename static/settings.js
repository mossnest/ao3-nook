// Appearance settings: theme, text size, width, and line spacing.
// They are saved in this browser and apply to every page. The values are set as
// data-* attributes on <html> and style.css does the rest.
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
  });
})();
