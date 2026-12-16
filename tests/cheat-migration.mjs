import test from "node:test";
import assert from "node:assert/strict";
import { migrationSummary } from "../ui/cheat-library.ts";

const migrated = {
  scope: "library",
  resources: [
    { id: "a", name: "示例表", status: "new", added_versions: 2 },
    { id: "b", name: "旧表", status: "merged", added_versions: 1 },
    { id: "c", name: "无变化", status: "duplicate", added_versions: 0 },
    { id: "d", name: "删掉的", status: "deleted", added_versions: 0 },
  ],
  games: [{ entry_id: "e", title: "示例游戏", game_id: 3, created: true, same_title: [1] }],
  defaults: 1, kept_defaults: 0, authors: 2, files: 4,
};

test("the migration summary names what changes, what stays deleted and that trust is local", () => {
  const preview = migrationSummary(migrated, false);
  assert.match(preview, /^全库迁移包：将新增 1 份资源，将为 1 份已有资源补充 1 个版本，1 份已存在无变化。已校验 4 个原件指纹。/);
  assert.match(preview, /将新建 1 个游戏条目（本机尚无安装）：示例游戏。/);
  assert.match(preview, /已有同名游戏，未按名称自动匹配/);
  assert.match(preview, /1 份资源已在本库删除，不会恢复：删掉的。/);
  assert.match(preview, /本机信任不随迁移/);
  const done = migrationSummary({ ...migrated, games: [], defaults: 0, authors: 0, resources: [] }, true);
  assert.equal(done, "全库迁移包：新增 0 份资源，为 0 份已有资源补充 0 个版本，0 份已存在无变化。已校验 4 个原件指纹。\n本机信任不随迁移，使用前请重新确认。");
});
