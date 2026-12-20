import type { JSX } from "nsh";
import { Window } from "nsh/desktop";

/** The launcher's main window: frameless with the app-drawn title bar, resizable, bounds restored. */
export function MainWindow(props: {
  children: JSX.Element;
  onOpenChange?: (event: { open: boolean }) => void;
}) {
  return (
    <Window
      id="main"
      title="游戏启动器"
      defaultSize={{ width: 1100, height: 820 }}
      minSize={{ width: 420, height: 420 }}
      titleBar={{ style: "hidden", controls: "app" }}
      shadow
      restoreBounds
      onOpenChange={props.onOpenChange}
    >
      {props.children}
    </Window>
  );
}
