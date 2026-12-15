type Theme = "light" | "dark";

const themeKey = "game-launcher-theme";
const coverBlendKey = "game-launcher-cover-blend";

function readPreference(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function savePreference(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Keep the current appearance for this session.
  }
}

/** The theme the player chose, or the system one; other windows follow the main window. */
export function preferredTheme(): Theme {
  const stored = readPreference(themeKey);
  if (stored === "light" || stored === "dark") return stored;
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function mountAppearance(): void {
  const root = document.documentElement;
  const systemTheme = matchMedia("(prefers-color-scheme: dark)");
  const options = document.querySelector<HTMLDivElement>("#appearance-options")!;
  const choices = options.querySelectorAll<HTMLButtonElement>("[data-theme-choice]");
  const coverBlend = options.querySelector<HTMLInputElement>("#cover-blend")!;
  const coverBlendValue = options.querySelector<HTMLSpanElement>("#cover-blend-value")!;
  const toolbarMaterial = document.querySelector(".toolbar-material")!;
  const storedTheme = readPreference(themeKey);
  let preference: Theme | undefined = storedTheme === "light" || storedTheme === "dark" ? storedTheme : undefined;

  function applyTheme(): void {
    const theme = preference ?? (systemTheme.matches ? "dark" : "light");
    root.dataset.theme = theme;
    for (const choice of choices) {
      choice.setAttribute("aria-pressed", String(choice.dataset.themeChoice === theme));
    }
    toolbarMaterial.dispatchEvent(new Event("glass-measure"));
    document.querySelector("#add-game")?.dispatchEvent(new Event("glass-measure"));
  }

  function previewCoverBlend(): void {
    root.style.setProperty("--cover-blend", String(coverBlend.valueAsNumber / 100));
    const percent = coverBlend.value + "%";
    coverBlendValue.textContent = percent;
    coverBlend.setAttribute("aria-valuetext", percent);
  }

  for (const choice of choices) {
    choice.addEventListener("click", () => {
      preference = choice.dataset.themeChoice === "dark" ? "dark" : "light";
      savePreference(themeKey, preference);
      applyTheme();
    });
  }
  systemTheme.addEventListener("change", () => {
    if (!preference) applyTheme();
  });

  const storedBlend = readPreference(coverBlendKey);
  if (storedBlend !== null && /^(?:[0-9]{1,2}|100)$/.test(storedBlend)) coverBlend.value = storedBlend;
  coverBlend.addEventListener("input", previewCoverBlend);
  coverBlend.addEventListener("change", () => savePreference(coverBlendKey, coverBlend.value));

  applyTheme();
  previewCoverBlend();
}
