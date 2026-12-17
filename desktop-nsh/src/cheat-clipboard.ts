import { Clipboard } from "nsh";

/** Copies text to the clipboard and reports how it went. Nothing else is done with it. */
export async function copyText(
  text: string,
  done: (message: string) => void,
  ok: string,
): Promise<void> {
  try {
    const result = await Clipboard.writeText(text);
    done(result === "failed" ? "复制失败" : ok);
  } catch (error) {
    done("复制失败：" + String(error));
  }
}
