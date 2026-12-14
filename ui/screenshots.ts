type Settings = {
  enabled: boolean;
  key: number;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  root: string;
  sound: boolean;
};

export function mountScreenshots() {
  const { invoke } = window.__TAURI__.core;
  const dialog = document.querySelector<HTMLDialogElement>("#screenshot-settings")!;
  const form = dialog.querySelector("form")!;
  const fields = dialog.querySelector("fieldset")!;
  const key = dialog.querySelector("select")!;
  const error = dialog.querySelector<HTMLElement>("[role=alert]")!;
  const input = (name: string) => form.elements.namedItem(name) as HTMLInputElement;
  for (let i = 1; i <= 24; i++) key.add(new Option("F" + i, String(111 + i)));
  const extra = document.createElement("optgroup");
  extra.label = "字母和数字";
  for (const letter of "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789") {
    extra.append(new Option(letter, String(letter.charCodeAt(0))));
  }
  key.append(extra);

  function refresh() {
    extra.disabled = !input("ctrl").checked && !input("alt").checked;
    if (extra.disabled && Number(key.value) < 112) key.value = "123";
  }

  function report(reason: unknown) {
    error.textContent = String(reason);
    error.hidden = false;
  }

  document.querySelector("#open-screenshot-settings")!.addEventListener("click", async () => {
    error.hidden = true;
    try {
      const settings = await invoke<Settings>("screenshot_settings");
      for (const name of ["enabled", "sound", "ctrl", "alt", "shift"] as const) {
        input(name).checked = settings[name];
      }
      input("root").value = settings.root;
      key.value = String(settings.key);
      refresh();
      dialog.showModal();
    } catch (reason) {
      document.querySelector("#status")!.textContent = "无法读取截图设置 · " + String(reason);
    }
  });

  form.addEventListener("change", refresh);
  dialog.querySelector("#screenshot-reset")!.addEventListener("click", () => {
    for (const name of ["ctrl", "alt", "shift"]) input(name).checked = false;
    key.value = "123";
    refresh();
  });
  dialog.querySelector("#screenshot-browse")!.addEventListener("click", async () => {
    try {
      const path = await invoke<string | null>("choose_path", { kind: "screenshots" });
      if (path) input("root").value = path;
    } catch (reason) { report(reason); }
  });
  dialog.querySelector("#screenshot-cancel")!.addEventListener("click", () => dialog.close());
  dialog.addEventListener("cancel", event => {
    if (fields.disabled) event.preventDefault();
  });
  form.addEventListener("submit", async event => {
    event.preventDefault();
    const settings: Settings = {
      enabled: input("enabled").checked, sound: input("sound").checked,
      ctrl: input("ctrl").checked, alt: input("alt").checked, shift: input("shift").checked,
      key: Number(key.value), root: input("root").value.trim(),
    };
    fields.disabled = true;
    error.hidden = true;
    try {
      await invoke("save_screenshot_settings", { settings });
      dialog.close();
    } catch (reason) { report(reason); }
    finally { fields.disabled = false; }
  });
}
