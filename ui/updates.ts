const delay = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

export async function startUpdates(isBusy: () => boolean): Promise<void> {
  const { invoke } = window.__TAURI__.core;
  const [version, enabled, result] = await invoke<[string, boolean, string]>("update_start");
  const dialog = document.querySelector<HTMLDialogElement>("#updates")!;
  const check = dialog.querySelector<HTMLButtonElement>("#check-update")!;
  const toggle = dialog.querySelector<HTMLInputElement>("#automatic-updates")!;
  const verbose = dialog.querySelector<HTMLInputElement>("#verbose-logging")!;
  const logFolder = dialog.querySelector<HTMLElement>("#log-folder")!;
  const openLogs = dialog.querySelector<HTMLButtonElement>("#open-logs")!;
  const info = dialog.querySelector<HTMLElement>("output")!;
  const notice = document.querySelector<HTMLButtonElement>("#update-notice")!;
  const key = "automatic-updates";
  toggle.checked = enabled;
  try { toggle.checked = enabled && localStorage.getItem(key) !== "off"; }
  catch { toggle.checked = false; }
  toggle.disabled = check.disabled = !enabled;
  toggle.onchange = () => {
    try { localStorage.setItem(key, toggle.checked ? "on" : "off"); }
    catch { show("无法保存更新偏好", false); }
  };
  dialog.querySelector("h2")!.textContent = "游戏启动器 v" + version;
  const log = await invoke<{ level: string; folder: string }>("log_settings");
  verbose.checked = log.level === "debug";
  logFolder.textContent = log.folder;
  verbose.onchange = async () => {
    try {
      const level = await invoke<string>("save_log_level", { level: verbose.checked ? "debug" : "info" });
      verbose.checked = level === "debug";
      show(level === "debug" ? "已开启详细日志" : "已恢复常规日志", false);
    } catch (error) {
      verbose.checked = !verbose.checked;
      show("无法保存日志设置 · " + String(error), false);
    }
  };
  openLogs.onclick = () => void invoke("open_logs");
  document.querySelector<HTMLButtonElement>("#about-updates")!.onclick = () => dialog.showModal();
  dialog.querySelector<HTMLButtonElement>("#release-page")!.onclick = () => void invoke("release_page");
  notice.onclick = () => { notice.hidden = true; dialog.showModal(); };
  function show(text: string, toast = true) {
    info.textContent = notice.textContent = text;
    notice.hidden = !toast || dialog.open;
  }
  let lastInput = -Infinity;
  for (const event of ["pointerdown", "keydown", "wheel", "input"]) {
    window.addEventListener(event, () => { lastInput = performance.now(); }, true);
  }
  const idle = () => !document.querySelector("dialog[open]") && !isBusy()
    && performance.now() - lastInput > 15000;
  async function run(manual: boolean) {
    if (check.disabled) return;
    check.disabled = true;
    let timer = 0;
    try {
      show("正在检查更新…", false);
      timer = window.setInterval(async () => {
        const progress = await invoke<number>("update_progress");
        if (timer && progress) show("正在下载更新 · " + progress + "%");
      }, 500);
      const next = await invoke<string | null>("check_update");
      clearInterval(timer);
      timer = 0;
      if (!next) { show("已是最新版本", false); return; }
      if (manual) dialog.close();
      while (manual || toggle.checked) {
        show("v" + next + " 已就绪，空闲时自动重启");
        while (!idle() && (manual || toggle.checked)) await delay(1000);
        if (!manual && !toggle.checked) break;
        show("即将自动重启，安装 v" + next);
        await delay(2500);
        if (!idle() || (!manual && !toggle.checked)) continue;
        document.body.inert = true;
        if (await invoke<boolean>("install_update")) return;
        document.body.inert = false;
        show("正在等待游玩会话或其他窗口结束");
        await delay(15000);
      }
      show("已暂停自动更新", false);
    } catch (error) {
      document.body.inert = false;
      console.warn(error);
      show("更新未完成，可重试或从发布页手动下载", manual || !String(error).includes("sending request"));
    } finally {
      clearInterval(timer);
      timer = 0;
      check.disabled = false;
    }
  }
  check.onclick = () => void run(true);
  if (!enabled) show("当前构建未启用更新", false);
  else if (result === "updated") show("已更新至 v" + version + " · 查看更新日志");
  else if (result === "failed") show("安装失败，已保留原版本 · 手动下载");
  else if (toggle.checked) void run(false);
}
