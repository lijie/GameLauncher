import { effect, signal, Text, View } from "nsh";
import { Button, Input } from "nsh/base";
import { copyText } from "./cheat-clipboard";
import type { CheatsApi, Entry, Fields, PromptItem } from "./cheats-api";
import {
  blankFields,
  copyable,
  fieldLabels,
  statusLabels,
  templates,
} from "./cheat-prompts";
import { Field, multiInput, rowClass, smallButton, StatusLine } from "./cheat-ui";

/**
 * Builds every prompt from the current game or the whole library, shows what was filled, and
 * copies one. Nothing is executed, imported or granted here; an Agent reads the copied text.
 *
 * The form starts from what the library filled, and only the fields the player actually edits are
 * sent back, so clearing one is respected instead of being refilled from the library.
 */
export function Prompts(props: {
  api: CheatsApi;
  game?: Entry;
  close: () => void;
  onRun?: () => void;
}) {
  const fields = signal<Fields>(blankFields());
  const edited = signal<Fields>(blankFields());
  const items = signal<PromptItem[]>([]);
  const errors = signal<string[]>([]);
  const open = signal<string | null>(null);
  const notice = signal("");
  const busy = signal(false);
  const chosen = signal<string[]>([...templates]);
  let seeded = false;

  // Only the fields the player changed travel back; the library fills the rest.
  const overrides = (): Record<string, string> => {
    const current = edited();
    const result: Record<string, string> = {};
    for (const [key] of fieldLabels) {
      if (current[key] !== "") result[key] = current[key];
    }
    return result;
  };

  // Typing must not fire a fill per keystroke, so the fill waits for a pause.
  effect(() => {
    const list = chosen();
    const sent = overrides();
    const gameId = props.game?.id ?? null;
    if (!list.length) {
      items.set([]);
      errors.set([]);
      return;
    }
    let live = true;
    const timer = setTimeout(() => {
      busy.set(true);
      props.api
        .cheatPrompts(list, gameId, sent)
        .then(({ fields: filled, report }) => {
          if (!live) return;
          // Seed the form once from the library, so the player edits real values, not blanks.
          if (!seeded) fields.set(filled);
          seeded = true;
          items.set(report.items);
          errors.set(report.errors.map((e) => e.message));
        })
        .catch((reason) => {
          if (!live) return;
          items.set([]);
          errors.set([String(reason)]);
        })
        .finally(() => {
          if (live) busy.set(false);
        });
    }, 350);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  const shown = () => items().find((item) => item.template === open());
  const toggle = (template: string) => {
    open.set(null);
    notice.set("");
    chosen.update((list) =>
      list.includes(template) ? list.filter((t) => t !== template) : [...list, template],
    );
  };
  const show = (item: PromptItem) => open.set(open() === item.template ? null : item.template);

  return (
    <View testID="prompts-panel" class="flex flex-col gap-3 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-5">
      <View class={rowClass}>
        <View testID="prompts-heading">
          <Text class="text-sm font-medium text-foreground">
            {"Agent 提示词" + (props.game ? " · " + props.game.title : " · 整个库")}
          </Text>
        </View>
        <Button testID="prompts-close" onPress={props.close} class={smallButton}>
          关闭
        </Button>
      </View>
      <Text class="text-sm text-muted-foreground">
        选择模板并补充字段，然后复制交给外部 Agent。启动器不内置模型，也不会上传这些内容。
      </Text>
      <If when={props.game && props.onRun}>
        <View class={rowClass}>
          <Button testID="prompts-run" onPress={() => props.onRun?.()} class={smallButton}>
            运行…
          </Button>
          <Text class="text-xs text-muted-foreground">
            {"启动器用设置里的命令模板代为运行这一款游戏的 " + templates[0] + "，运行前会显示将执行的完整命令行。"}
          </Text>
        </View>
      </If>
      <View class={rowClass}>
        {templates.map((template) => (
          <Button
            testID={"template-" + template}
            selected={chosen().includes(template)}
            onPress={() => toggle(template)}
            class={smallButton + (chosen().includes(template) ? " bg-accent" : "")}
          >
            {(chosen().includes(template) ? "✓ " : "") + template}
          </Button>
        ))}
      </View>
      <View class="flex flex-row flex-wrap gap-3">
        {fieldLabels.map(([key, text]) => (
          <View class="min-w-64 flex-1">
            <Field label={text}>
              <Input
                testID={"prompt-field-" + key}
                accessibilityLabel={text}
                multiline
                value={fields()[key]}
                onChange={(event) => {
                  const value = event.value;
                  fields.set({ ...fields(), [key]: value });
                  edited.set({ ...edited(), [key]: value });
                }}
                class={multiInput + " min-h-12"}
              />
            </Field>
          </View>
        ))}
      </View>
      <StatusLine testID="prompts-error" alert text={errors().join("；")} />
      <If when={busy()}>
        <View testID="prompts-busy" role="status">
          <Text class="text-sm text-muted-foreground">生成中…</Text>
        </View>
      </If>
      <If when={!chosen().length}>
        <View role="status">
          <Text class="text-sm text-muted-foreground">没有选择模板，请至少选择一个。</Text>
        </View>
      </If>
      {items().map((item) => (
        <View testID={"prompt-item-" + item.template} class="flex flex-col gap-2 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low p-3">
          <View class={rowClass}>
            <Text class="text-sm font-medium text-foreground">{item.title}</Text>
            <Text class="text-xs text-muted-foreground">{item.file + " · " + statusLabels[item.status]}</Text>
            <Button
              testID={"prompt-preview-" + item.template}
              selected={open() === item.template}
              onPress={() => show(item)}
              class={smallButton}
            >
              {open() === item.template ? "收起" : "预览"}
            </Button>
            <Button
              testID={"prompt-copy-" + item.template}
              disabled={!copyable(item)}
              onPress={() => {
                if (item.text) {
                  void copyText(item.text, notice.set, "已复制，未执行、未导入任何内容");
                }
              }}
              class={smallButton}
            >
              复制
            </Button>
          </View>
          <If when={shown()?.template === item.template && !!item.text}>
            <Text testID="prompt-text" class="text-xs text-foreground">{item.text ?? ""}</Text>
          </If>
          <If when={item.status === "needs_game"}>
            <Text class="text-xs text-muted-foreground">
              从「单款游戏」打开金手指页，或在上方填写游戏名后再复制。
            </Text>
          </If>
        </View>
      ))}
      <StatusLine testID="prompts-notice" text={notice()} />
      <Text class="text-xs text-muted-foreground">
        {"模板同样随发行包提供，可用 game-launcher cheats prompts --out DIR 导出。"}
      </Text>
    </View>
  );
}
