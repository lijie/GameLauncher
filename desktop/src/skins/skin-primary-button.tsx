import {
  Animated,
  cleanup,
  createAnimatedValue,
  effect,
  reduceMotion,
  signal,
  View,
} from "nsh";
import { Button, type ButtonProps } from "nsh/base";
import { Window } from "nsh/desktop";
import { primaryButton } from "../library-styles";
import { activeSkin } from "../theme";

const DEFAULT_WIDTH = 160;
const SHEEN_START_X = -68;
const SHEEN_BAR_WIDTH = 54;

function toTransparent(color: string): string {
  const rgba = color.match(/^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*[\d.]+)?\s*\)$/i);
  if (rgba) return `rgba(${rgba[1]}, ${rgba[2]}, ${rgba[3]}, 0)`;
  return "rgba(255, 255, 255, 0)";
}

/**
 * Core primary button wrapper used exclusively by `play-game` and `add-game` in `LibraryPage`.
 * - Default theme (`activeSkin() === null`): renders a plain `<Button>` with zero extra nodes.
 * - Animated skins with `primaryButtonSheen`: runs a clipped native-thread diagonal sheen sweep
 *   inside an inner `overflow: "hidden"` container so the outer button's `hoverStyle.boxShadow`
 *   glow is never clipped.
 */
export function SkinPrimaryButton(props: ButtonProps) {
  const skin = () => activeSkin();
  const sheen = () => skin()?.primaryButtonSheen ?? null;

  const sheenX = createAnimatedValue(SHEEN_START_X);
  const sheenVisible = signal(false);
  let btnWidth = DEFAULT_WIDTH;
  let sheenGen = 0;
  let activeAnim: { stop(): void } | null = null;

  let sheenRunning = false;

  const resetSheen = () => {
    if (!sheenRunning && activeAnim === null) {
      sheenX.set(SHEEN_START_X);
      return;
    }
    sheenRunning = false;
    sheenGen += 1;
    activeAnim?.stop();
    activeAnim = null;
    sheenVisible.set(false);
    sheenX.set(SHEEN_START_X);
  };

  const triggerSheen = () => {
    const cfg = sheen();
    if (!cfg || props.disabled || reduceMotion()) return;
    if (Window.get("main")?.state()?.focused === false) return;
    const gen = ++sheenGen;
    activeAnim?.stop();
    activeAnim = null;
    sheenRunning = true;
    sheenX.set(SHEEN_START_X);
    sheenVisible.set(true);
    const anim = Animated.timing(sheenX, {
      toValue: btnWidth + SHEEN_BAR_WIDTH,
      duration: cfg.durationMs,
      easing: "ease",
    });
    activeAnim = anim;
    void anim.start((res) => {
      if (gen !== sheenGen) return;
      activeAnim = null;
      sheenRunning = false;
      if (res.finished) sheenVisible.set(false);
    });
  };

  effect(() => {
    const mainFocused = Window.get("main")?.state()?.focused;
    if (props.disabled || mainFocused === false || reduceMotion() || !sheen()) {
      if (sheenRunning || activeAnim !== null) {
        sheenRunning = false;
        sheenGen += 1;
        activeAnim?.stop();
        activeAnim = null;
        sheenX.set(SHEEN_START_X);
        queueMicrotask(() => {
          if (!sheenRunning) sheenVisible.set(false);
        });
      }
    }
  });

  cleanup(resetSheen);

  return (
    <If
      when={skin()}
      else={
        <Button
          {...props}
          class={[primaryButton, props.class].filter(Boolean).join(" ")}
        />
      }
    >
      {(currentSkin) => {
        const recipe = () => currentSkin().recipes.primaryButton();
        const combinedClass = () =>
          [recipe().class, props.class].filter(Boolean).join(" ");
        const sheenCfg = () => currentSkin().primaryButtonSheen ?? null;

        return (
          <Button
            {...props}
            class={combinedClass()}
            style={[{ position: "relative" }, recipe().style, props.style]}
            hoverStyle={[recipe().hoverStyle, props.hoverStyle]}
            activeStyle={[recipe().activeStyle, props.activeStyle]}
            focusStyle={[recipe().focusStyle, props.focusStyle]}
            focusVisibleStyle={[recipe().focusVisibleStyle, props.focusVisibleStyle]}
            disabledStyle={[recipe().disabledStyle, props.disabledStyle]}
            onLayout={(e) => {
              if (e.bounds.size.width > 0) btnWidth = e.bounds.size.width;
              props.onLayout?.(e);
            }}
            onMouseEnter={(e) => {
              triggerSheen();
              props.onMouseEnter?.(e);
            }}
            onMouseLeave={(e) => {
              resetSheen();
              props.onMouseLeave?.(e);
            }}
            onPress={() => {
              resetSheen();
              props.onPress?.();
            }}
          >
            <If when={sheenCfg()}>
              {(cfg) => {
                const edgeColor = toTransparent(cfg().color);
                return (
                  <View
                    style={{
                      position: "absolute",
                      top: 0,
                      right: 0,
                      bottom: 0,
                      left: 0,
                      overflow: "hidden",
                      borderRadius: 9999,
                      pointerEvents: "none",
                    }}
                  >
                    <View
                      style={{
                        position: "absolute",
                        top: -16,
                        left: 0,
                        width: SHEEN_BAR_WIDTH,
                        height: 88,
                        pointerEvents: "none",
                        backgroundImage: `linear-gradient(90deg, ${edgeColor} 0%, ${cfg().color} 50%, ${edgeColor} 100%)`,
                        opacity: sheenVisible() ? 1 : 0,
                        transform: [{ translateX: sheenX }, { rotate: "18deg" }],
                      }}
                    />
                  </View>
                );
              }}
            </If>
            {props.children}
          </Button>
        );
      }}
    </If>
  );
}
