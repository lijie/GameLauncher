import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { GlassButton } from "./vendor/liquid-glass/glass-button";
import "./liquid-glass.css";

export function mountAddGameButton(host: HTMLElement, onClick: () => void) {
  const root = createRoot(host);
  let disabled = true;

  function render(): void {
    flushSync(() => {
      root.render(
        <GlassButton
          id="add-game"
          material="tinted"
          className="liquid-primary"
          pull={false}
          disabled={disabled}
          onClick={onClick}
        >
          添加游戏
        </GlassButton>,
      );
    });
  }

  render();
  const button = host.querySelector("button")!;

  return {
    button,
    setDisabled(next: boolean): void {
      if (disabled === next) return;
      disabled = next;
      render();
    },
  };
}
