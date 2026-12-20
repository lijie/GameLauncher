import { Text, View } from "nsh";
import { Button, Checkbox, Progress } from "nsh/base";
import { primaryButtonRecipe, secondaryButton } from "./library-styles";
import type { UpdatesController } from "./updates";

/** The "关于与更新" section: version, updates with progress and install, and the log settings. */
export function AboutUpdatesSection(props: { updates: UpdatesController }) {
  const updates = props.updates;
  const verbose = () => updates.logLevel() === "debug";
  const canCheck = () => updates.enabled() && !updates.checking();
  const primary = () => primaryButtonRecipe();
  return (
    <View testID="about-updates" class="flex flex-col gap-3">
      <View testID="update-version">
        <Text class="text-sm text-foreground">{"游戏启动器 v" + updates.version()}</Text>
      </View>
      <Checkbox
        testID="automatic-updates"
        checked={updates.automatic()}
        disabled={!updates.enabled()}
        onChange={(event) => updates.setAutomatic(event.checked)}
        class="flex-row items-center gap-2"
      >
        <Text class="text-sm text-foreground">自动检查并安装更新</Text>
      </Checkbox>
      <View
        testID="update-logs"
        class="flex flex-col gap-2 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-5"
      >
        <Text class="text-xs font-medium text-muted-foreground">日志</Text>
        <Checkbox
          testID="verbose-logging"
          checked={verbose()}
          onChange={(event) => void updates.setVerbose(event.checked)}
          class="flex-row items-center gap-2"
        >
          <Text class="text-sm text-foreground">记录详细日志，排查问题时使用</Text>
        </Checkbox>
        <View testID="log-folder" accessibilityLiveRegion="polite">
          <Text class="text-xs text-muted-foreground">{updates.logFolder()}</Text>
        </View>
        <View class="flex flex-row">
          <Button testID="open-logs" onPress={() => void updates.openLogs()} class={secondaryButton}>
            打开日志文件夹
          </Button>
        </View>
      </View>
      <If when={updates.checking() && updates.progress() > 0}>
        <View testID="update-progress">
          <Progress
            value={updates.progress()}
            accessibilityLabel="更新下载进度"
            trackClass="h-2 rounded-full bg-muted"
            indicatorClass="h-2 rounded-full bg-primary"
          />
        </View>
      </If>
      <View testID="update-status" role="status" accessibilityLiveRegion="polite">
        <Text class="text-sm text-muted-foreground">{updates.status()}</Text>
      </View>
      <View class="flex flex-row flex-wrap justify-end gap-2">
        <Button
          testID="release-page"
          onPress={() => void updates.openReleasePage()}
          class={secondaryButton}
        >
          更新日志与下载
        </Button>
        <Button
          testID="check-update"
          disabled={!canCheck()}
          onPress={() => void updates.check(true)}
          class={secondaryButton}
        >
          检查更新
        </Button>
        <If when={updates.ready() !== null}>
          <Button
            testID="install-update"
            disabled={updates.installing()}
            onPress={() => void updates.installNow()}
            class={primary().class}
            style={primary().style}
            hoverStyle={primary().hoverStyle}
            activeStyle={primary().activeStyle}
            focusStyle={primary().focusStyle}
            focusVisibleStyle={primary().focusVisibleStyle}
            disabledStyle={primary().disabledStyle}
          >
            {"立即安装 v" + updates.ready()}
          </Button>
        </If>
      </View>
    </View>
  );
}
