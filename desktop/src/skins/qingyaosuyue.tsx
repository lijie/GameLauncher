import {
  Animated,
  Canvas,
  cleanup,
  createAnimatedValue,
  effect,
  Path2D,
  Shader,
  View,
  type ViewStyle,
} from "nsh";
import type { ScrollbarTheme } from "nsh/base";
import {
  QINGYAOSUYUE_BACKDROP_WGSL,
  QINGYAOSUYUE_STATIC_GRADIENT,
} from "./qingyaosuyue-backdrop.wgsl";
import { compileSkinTheme, type SkinPalette } from "./theme-compiler";
import type { SkinDefinition, SkinRecipe, SurfaceMode } from "./types";

const CYCLE_SECONDS = 120;
const SERIF_TITLE_FONT_STACK = '"Noto Serif SC", "Source Han Serif SC", "STSong", "SimSun", serif';
const GLASS_MULTI_SHADOW =
  "0 10px 28px rgba(45, 77, 74, 0.08), inset 0 1px 0 rgba(255, 255, 255, 0.85), inset 0 -1px 0 rgba(188, 155, 108, 0.16)";

/** Opaque Tier 1 palette for 「青瑶素月」 (`alpha = 1`, WCAG AA ≥ 4.5:1 on body/button text). */
export const QINGYAOSUYUE_PALETTE: SkinPalette = {
  background: "#EDF2F1",
  backgroundStart: "#F3F6F5",
  backgroundEnd: "#CFE0DD",
  surfaceLowest: "#F6F9F8",
  surfaceLow: "#F3F6F5",
  surface: "#ECF1F0",
  surfaceHigh: "#E3ECEA",
  surfaceHighest: "#FFFFFF",
  foreground: "#2A3131",
  mutedForeground: "#5B6463",
  primary: "#3B5F5C",
  primaryForeground: "#F3F6F5",
  secondary: "#DCE6E5",
  secondaryForeground: "#2D4D4A",
  border: "#C9BDB0",
  outline: "#7A8A89",
  scrim: "#1F3331",
  destructive: "#A62C2B",
  destructiveForeground: "#FFFFFF",
  charts: ["#3B5F5C", "#5D7E7C", "#BC9B6C", "#7A9493", "#9A7B4F"],
  radius: "1rem",
};

const scrollbarTheme: ScrollbarTheme = {
  mode: "scrolling",
  minThumbLength: 48,
  vertical: {
    class: "absolute inset-y-1 right-1 w-2 rounded-full",
    style: { backgroundColor: "rgba(122, 148, 147, 0.20)" },
    thumbClass: "w-full rounded-full",
    thumbStyle: {
      backgroundImage: "linear-gradient(180deg, #7A9493 0%, #9EB5B3 50%, #BC9B6C 100%)",
    },
  },
  horizontal: {
    class: "absolute inset-x-1 bottom-1 h-2 rounded-full",
    style: { backgroundColor: "rgba(122, 148, 147, 0.20)" },
    thumbClass: "h-full rounded-full",
    thumbStyle: {
      backgroundImage: "linear-gradient(90deg, #7A9493 0%, #9EB5B3 50%, #BC9B6C 100%)",
    },
  },
};

function glassOrSolidPanel(mode: SurfaceMode, blurPx: number, solidShadow: string): ViewStyle {
  if (mode === "glass") {
    return {
      backgroundColor: "rgba(243, 246, 245, 0.76)",
      backdropFilter: `blur(${blurPx}px)`,
      borderWidth: 1,
      borderColor: "rgba(188, 155, 108, 0.52)",
      boxShadow: GLASS_MULTI_SHADOW,
    };
  }
  return {
    backgroundColor: "#F6F9F8",
    borderWidth: 1,
    borderColor: "rgba(188, 155, 108, 0.45)",
    boxShadow: solidShadow,
  };
}

function QingyaosuyueBackdrop(props: {
  paused: () => boolean;
  renderMode: () => "shader" | "static";
  onShaderError: (msg: string) => void;
}) {
  const uTime = createAnimatedValue(0);
  let animGen = 0;
  let capturedPhase = 0;
  let activeAnim: { stop(): void } | null = null;
  let prevRunning = false;

  const stopAndCapture = () => {
    const gen = ++animGen;
    activeAnim?.stop();
    activeAnim = null;
    void uTime.stop().then(async (res) => {
      const val = await uTime.getValue().catch(() => res.value);
      if (gen !== animGen) return;
      const safe = Number.isFinite(val) ? val : 0;
      capturedPhase = ((safe % CYCLE_SECONDS) + CYCLE_SECONDS) % CYCLE_SECONDS;
    });
  };

  const startOrResume = () => {
    const gen = ++animGen;
    activeAnim?.stop();
    activeAnim = null;
    const startT = capturedPhase;
    const remaining = Math.max(0, CYCLE_SECONDS - startT);

    const startLoop = () => {
      if (gen !== animGen || props.paused() || props.renderMode() !== "shader") return;
      uTime.set(0);
      const loopAnim = Animated.loop(
        Animated.timing(uTime, {
          toValue: CYCLE_SECONDS,
          duration: CYCLE_SECONDS * 1000,
          easing: "linear",
          frameRate: 30,
        }),
        { resetBeforeIteration: true },
      );
      activeAnim = loopAnim;
      void loopAnim.start();
    };

    if (startT > 0.001 && remaining > 0.05) {
      uTime.set(startT);
      const catchUp = Animated.timing(uTime, {
        toValue: CYCLE_SECONDS,
        duration: remaining * 1000,
        easing: "linear",
        frameRate: 30,
      });
      activeAnim = catchUp;
      void catchUp.start((res) => {
        if (res.finished && gen === animGen && !props.paused() && props.renderMode() === "shader") {
          capturedPhase = 0;
          startLoop();
        }
      });
    } else {
      startLoop();
    }
  };

  effect(() => {
    const shouldRun = props.renderMode() === "shader" && !props.paused();
    if (shouldRun && !prevRunning) {
      prevRunning = true;
      startOrResume();
    } else if (!shouldRun && prevRunning) {
      prevRunning = false;
      stopAndCapture();
    }
  });

  cleanup(() => {
    animGen += 1;
    activeAnim?.stop();
    activeAnim = null;
  });

  return (
    <If
      when={props.renderMode() === "shader"}
      else={
        <View
          testID="skin-backdrop-static"
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            width: "100%",
            height: "100%",
            pointerEvents: "none",
            zIndex: 0,
            backgroundColor: "#E7F0EE",
            backgroundImage: QINGYAOSUYUE_STATIC_GRADIENT,
          }}
        />
      }
    >
      <Shader
        testID="skin-backdrop-shader"
        source={QINGYAOSUYUE_BACKDROP_WGSL}
        uniforms={{ u_time: uTime }}
        paused={props.paused()}
        renderScale={0.5}
        onError={(e) => props.onShaderError(e.message || "WGSL shader pipeline error")}
        style={{
          position: "absolute",
          top: 0,
          left: 0,
          width: "100%",
          height: "100%",
          pointerEvents: "none",
          zIndex: 0,
        }}
      />
    </If>
  );
}

function TopBarCloudOrnament() {
  return (
    <Canvas
      style={{
        position: "absolute",
        right: 148,
        top: 12,
        width: 180,
        height: 40,
        opacity: 0.72,
        pointerEvents: "none",
      }}
      draw={(cx, size) => {
        const k = size.width / 180;
        cx.save();
        cx.scale(k, k);

        const grad = cx.createLinearGradient(0, 0, 180, 0);
        grad.addColorStop(0, "rgba(188, 155, 108, 0.0)");
        grad.addColorStop(0.35, "rgba(188, 155, 108, 0.52)");
        grad.addColorStop(0.75, "rgba(122, 148, 147, 0.42)");
        grad.addColorStop(1, "rgba(122, 148, 147, 0.0)");

        const cloud = new Path2D(
          "M 8 28 C 26 28, 30 14, 48 16 C 58 17, 60 25, 72 24 C 84 23, 86 10, 104 12 C 118 13, 120 22, 134 21 C 148 20, 154 12, 174 14",
        );
        cx.strokeStyle = grad;
        cx.lineWidth = 1.35;
        cx.lineCap = "round";
        cx.stroke(cloud);

        const curl = new Path2D(
          "M 46 25 C 52 21, 58 21, 61 25 C 63 28, 59 31, 55 30 M 102 20 C 107 16, 113 17, 115 21 C 116 24, 113 26, 110 25",
        );
        cx.strokeStyle = "rgba(188, 155, 108, 0.48)";
        cx.lineWidth = 1.0;
        cx.stroke(curl);

        const dots = new Path2D();
        dots.arc(72, 24, 1.8, 0, Math.PI * 2);
        dots.arc(134, 21, 1.4, 0, Math.PI * 2);
        cx.fillStyle = "rgba(188, 155, 108, 0.72)";
        cx.fill(dots);

        cx.restore();
      }}
    />
  );
}

function SelectedCardBracketsOverlay() {
  return (
    <Canvas
      style={{
        position: "absolute",
        top: 0,
        left: 0,
        width: "100%",
        height: "100%",
        pointerEvents: "none",
      }}
      draw={(cx, size) => {
        const w = size.width;
        const h = size.height;
        const pad = 5;
        const len = Math.min(18, Math.min(w, h) * 0.22);
        const r = 6;

        const path = new Path2D();
        path.moveTo(pad, pad + len);
        path.lineTo(pad, pad + r);
        path.quadraticCurveTo(pad, pad, pad + r, pad);
        path.lineTo(pad + len, pad);

        path.moveTo(w - pad - len, pad);
        path.lineTo(w - pad - r, pad);
        path.quadraticCurveTo(w - pad, pad, w - pad, pad + r);
        path.lineTo(w - pad, pad + len);

        path.moveTo(pad, h - pad - len);
        path.lineTo(pad, h - pad - r);
        path.quadraticCurveTo(pad, h - pad, pad + r, h - pad);
        path.lineTo(pad + len, h - pad);

        path.moveTo(w - pad - len, h - pad);
        path.lineTo(w - pad - r, h - pad);
        path.quadraticCurveTo(w - pad, h - pad, w - pad, h - pad - r);
        path.lineTo(w - pad, h - pad - len);

        cx.strokeStyle = "#BC9B6C";
        cx.lineWidth = 1.6;
        cx.lineCap = "round";
        cx.stroke(path);

        const ticks = new Path2D();
        const tp = pad + 4;
        ticks.rect(tp - 0.9, tp - 0.9, 1.8, 1.8);
        ticks.rect(w - tp - 0.9, tp - 0.9, 1.8, 1.8);
        ticks.rect(tp - 0.9, h - tp - 0.9, 1.8, 1.8);
        ticks.rect(w - tp - 0.9, h - tp - 0.9, 1.8, 1.8);
        cx.fillStyle = "rgba(229, 209, 168, 0.95)";
        cx.fill(ticks);
      }}
    />
  );
}

function DetailPanelWatermark() {
  return (
    <View
      style={{
        position: "absolute",
        top: 6,
        right: 6,
        bottom: 6,
        left: 6,
        borderRadius: 18,
        borderWidth: 1,
        borderColor: "rgba(188, 155, 108, 0.22)",
        pointerEvents: "none",
      }}
    >
      <Canvas
        style={{
          position: "absolute",
          right: 6,
          bottom: 4,
          width: 140,
          height: 92,
          opacity: 0.85,
          pointerEvents: "none",
        }}
        draw={(cx, size) => {
          const k = size.width / 140;
          cx.save();
          cx.scale(k, k);

          const glow = cx.createRadialGradient(98, 38, 4, 98, 38, 40);
          glow.addColorStop(0, "rgba(229, 209, 168, 0.36)");
          glow.addColorStop(0.55, "rgba(207, 224, 221, 0.16)");
          glow.addColorStop(1, "rgba(207, 224, 221, 0.0)");
          cx.fillStyle = glow;
          cx.fillRect(50, 0, 90, 82);

          const moon = new Path2D();
          moon.arc(98, 38, 22, 0, Math.PI * 2);
          cx.strokeStyle = "rgba(188, 155, 108, 0.42)";
          cx.lineWidth = 1.2;
          cx.stroke(moon);

          const crescent = new Path2D("M 92 20 A 20 20 0 1 1 82 50 A 15 15 0 1 0 92 20 Z");
          cx.fillStyle = "rgba(188, 155, 108, 0.16)";
          cx.fill(crescent);

          const cloud = new Path2D(
            "M 18 72 C 42 72, 48 56, 70 58 C 82 59, 88 66, 102 64 C 114 62, 122 54, 134 56",
          );
          cx.strokeStyle = "rgba(122, 148, 147, 0.42)";
          cx.lineWidth = 1.2;
          cx.lineCap = "round";
          cx.stroke(cloud);

          const cloud2 = new Path2D("M 42 80 C 60 80, 68 72, 86 73 C 102 74, 114 70, 128 72");
          cx.strokeStyle = "rgba(188, 155, 108, 0.34)";
          cx.lineWidth = 0.9;
          cx.stroke(cloud2);

          cx.restore();
        }}
      />
    </View>
  );
}

const primaryButtonRecipe: SkinRecipe = {
  class: "h-10 flex-row items-center justify-center gap-2 rounded-full px-5 text-sm font-medium text-md-sys-color-on-primary",
  style: {
    backgroundColor: "#3B5F5C",
    backgroundImage: "linear-gradient(135deg, #4D6F6D 0%, #3B5F5C 60%, #2D4D4A 100%)",
    borderWidth: 1,
    borderColor: "rgba(229, 209, 168, 0.65)",
  },
  hoverStyle: {
    transform: "translateY(-1px)",
    boxShadow: "0 4px 12px rgba(188, 155, 108, 0.35)",
  },
  activeStyle: {
    transform: "scale(0.985)",
  },
  disabledStyle: {
    opacity: 0.45,
  },
};

/** Built-in dynamic skin 「青瑶素月」 (`"glass"` locked to `blur`, `renderScale={0.5}`). */
export const qingyaosuyueSkin: SkinDefinition = {
  id: "qingyaosuyue",
  label: "青瑶素月",
  subtitle: "浅色 · 动态背景",
  previewColors: ["#F6F9F8", "#3B5F5C", "#BC9B6C"],
  baseColorScheme: "light",
  hasAnimatedBackdrop: true,
  allowCoverAmbientLight: false,
  theme: compileSkinTheme(QINGYAOSUYUE_PALETTE),
  scrollbarTheme,
  primaryButtonSheen: {
    color: "rgba(229, 209, 168, 0.36)",
    durationMs: 550,
  },
  recipes: {
    topBar: (mode) => ({
      class: "",
      style: glassOrSolidPanel(mode, 16, "0 4px 14px rgba(45, 77, 74, 0.06)"),
    }),
    plaque: (mode) => ({
      class: "",
      style: glassOrSolidPanel(mode, 16, "0 4px 14px rgba(45, 77, 74, 0.06)"),
    }),
    card: (mode) => ({
      class: "",
      style:
        mode === "glass"
          ? {
              backgroundColor: "rgba(243, 246, 245, 0.80)",
              backdropFilter: "blur(12px)",
              borderWidth: 1,
              borderColor: "rgba(188, 155, 108, 0.34)",
              boxShadow: "0 4px 12px rgba(45, 77, 74, 0.06)",
            }
          : {
              backgroundColor: "#F6F9F8",
              borderWidth: 1,
              borderColor: "rgba(188, 155, 108, 0.34)",
              boxShadow: "0 2px 8px rgba(45, 77, 74, 0.05)",
            },
    }),
    cardSelected: (mode) => ({
      class: "",
      style: {
        backgroundColor: mode === "glass" ? "rgba(250, 252, 251, 0.94)" : "#FFFFFF",
        borderWidth: 2,
        borderColor: "#BC9B6C",
        transform: "translateY(-3px)",
        boxShadow: "0 4px 12px rgba(188, 155, 108, 0.28)",
      },
    }),
    primaryButton: () => primaryButtonRecipe,
    dialog: () => ({
      class: "w-[560px] max-w-full flex-col gap-5 rounded-[28px] border p-6 shadow-xl",
      style: {
        backgroundColor: "#F6F9F8",
        borderWidth: 1,
        borderColor: "rgba(188, 155, 108, 0.52)",
        boxShadow: "0 14px 36px rgba(31, 51, 49, 0.18)",
      },
      backdropClass: "bg-[#1F3331]/35",
    }),
    divider: () => ({
      class: "h-px w-full",
      style: {
        backgroundImage:
          "linear-gradient(90deg, rgba(188, 155, 108, 0.0) 0%, rgba(188, 155, 108, 0.65) 28%, rgba(122, 148, 147, 0.55) 72%, rgba(122, 148, 147, 0.0) 100%)",
      },
    }),
    carouselScrollbar: () => ({
      trackClass: "h-2 flex-1 rounded-full",
      trackStyle: { backgroundColor: "rgba(122, 148, 147, 0.20)" },
      thumbClass: "h-full rounded-full",
      thumbStyle: {
        backgroundImage: "linear-gradient(90deg, #7A9493 0%, #9EB5B3 50%, #BC9B6C 100%)",
      },
    }),
    carouselContentClass: () => "flex flex-row items-start gap-4 px-1 pt-2 pb-2",
    displayTitle: () => ({
      class: "",
      style: { fontFamily: SERIF_TITLE_FONT_STACK },
    }),
  },
  ornaments: {
    backdrop: (props) => <QingyaosuyueBackdrop {...props} />,
    topBarOrnament: () => <TopBarCloudOrnament />,
    selectedCardOverlay: () => <SelectedCardBracketsOverlay />,
    detailPanelWatermark: () => <DetailPanelWatermark />,
  },
};
