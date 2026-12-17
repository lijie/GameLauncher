import { expect, test } from "nsh/test";
import {
  automaticPreference,
  initialUpdateStatus,
  updateFailureToast,
} from "./updates";

test("automatic updates start on unless disabled or turned off", () => {
  expect(automaticPreference(null, true)).toBe(true);
  expect(automaticPreference("on", true)).toBe(true);
  expect(automaticPreference("off", true)).toBe(false);
  expect(automaticPreference(null, false)).toBe(false);
  expect(automaticPreference("on", false)).toBe(false);
});

test("the initial status reports a disabled build or the previous attempt", () => {
  expect(initialUpdateStatus(false, "", "0.4.0")).toEqual({
    text: "当前构建未启用更新",
    toast: false,
  });
  expect(initialUpdateStatus(true, "updated", "0.4.0")).toEqual({
    text: "已更新至 v0.4.0 · 查看更新日志",
    toast: true,
  });
  expect(initialUpdateStatus(true, "failed", "0.4.0")).toEqual({
    text: "安装失败，已保留原版本 · 手动下载",
    toast: true,
  });
  expect(initialUpdateStatus(true, "", "0.4.0")).toBeNull();
});

test("update failures show a toast for manual checks and real errors", () => {
  expect(updateFailureToast(true, new Error("sending request failed"))).toBe(true);
  expect(updateFailureToast(false, new Error("sending request failed"))).toBe(false);
  expect(updateFailureToast(false, new Error("更新签名验证失败"))).toBe(true);
});
