import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { Shell } from "./src/shell";
import { restoreTheme } from "./src/theme";

void restoreTheme();

mount(() => (
  <Window
    id="main"
    title="游戏启动器"
    defaultSize={{ width: 1100, height: 780 }}
    minSize={{ width: 420, height: 420 }}
    titleBar={{ style: "hidden", controls: "app" }}
    shadow
    restoreBounds
  >
    <Shell />
  </Window>
));
