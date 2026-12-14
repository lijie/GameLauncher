//! Local-only working trees. Keep the handle alive until the tool exits.
use super::*;
use std::path::PathBuf;
use tempfile::TempDir;

pub struct RuntimeCopy {
    root: TempDir,
    resource: String,
    parent: Version,
    metadata: Metadata,
}

pub struct CopyReview {
    pub metadata: Metadata,
    pub entry: String,
    pub fingerprint: String,
    pub trusted: bool,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<String>,
}

type Tree = BTreeMap<String, String>;

impl RuntimeCopy {
    pub fn directory(&self) -> &Path {
        self.root.path()
    }

    pub fn discard(self) -> Result<()> {
        self.root.close()?;
        Ok(())
    }

    fn entry(&self) -> &str {
        self.parent.data.entry_path.as_deref().unwrap()
    }

    fn snapshot(&self) -> Result<(Tree, BTreeMap<String, Vec<u8>>)> {
        let paths = input::list_filtered(self.directory(), |_| true)?;
        input::check_tree(paths.iter().map(String::as_str), Default::default())?;
        let mut remaining = LIMIT;
        let mut tree = Tree::new();
        let mut objects = BTreeMap::new();
        for path in paths {
            let bytes = read_disk(&self.directory().join(&path), &mut remaining)?;
            let id = digest(&bytes);
            tree.insert(path, id.clone());
            objects.insert(id, bytes);
        }
        Ok((tree, objects))
    }

    fn fingerprint(&self, tree: &Tree) -> Result<String> {
        fingerprint(self.metadata.kind, self.entry(), tree)
    }
}

fn fingerprint(kind: Kind, entry: &str, tree: &Tree) -> Result<String> {
    if tree.len() == 1 && tree.contains_key(entry) {
        let hash = &tree[entry];
        return Ok(if kind == Kind::Ct {
            hash.clone()
        } else {
            format!("trainer:{hash}")
        });
    }
    // Sorted paths, unambiguous framing and a distinct namespace from raw CT hashes.
    let bytes = serde_json::to_vec(&(kind, entry, tree))?;
    Ok(format!("tree-v1:{}", digest(&bytes)))
}

impl Library {
    fn has_local_trust(&self, fingerprint: &str) -> Result<bool> {
        let trusted = self
            .0
            .prepare("SELECT 1 FROM local_cheat_trust WHERE fingerprint=?1")?
            .exists([fingerprint])?;
        Ok(trusted)
    }

    /// Report trust for intact originals only. Opening still requires a fresh copy review.
    pub fn inspect_originals(&self, resource: &str, version: &str) -> Result<bool> {
        let data = self
            .cheat_versions(resource)?
            .into_iter()
            .find(|v| v.id == version)
            .context("找不到版本")?
            .data;
        let entry = data.entry_path.as_deref().context("没有运行入口")?;
        let kind = entry_kind(entry).context("无效运行入口")?;
        check_files(data.files.iter().map(|f| f.path.as_str()))?;
        let mut tree = Tree::new();
        for file in &data.files {
            self.read_original(file)?;
            tree.insert(file.path.clone(), file.object_id.clone());
        }
        ensure!(tree.contains_key(entry), "缺少入口文件");
        self.has_local_trust(&fingerprint(kind, entry, &tree)?)
    }

    pub fn create_runtime_copy(&self, resource: &str, version: &str) -> Result<RuntimeCopy> {
        let parent = self
            .cheat_versions(resource)?
            .into_iter()
            .find(|v| v.id == version)
            .context("找不到版本")?;
        let mut metadata = self
            .cheat_resources()?
            .into_iter()
            .find(|r| r.id == resource)
            .context("找不到资源")?
            .metadata;
        if let Some(imported) = &parent.data.imported_metadata {
            ensure!(imported.kind == metadata.kind, "版本与资源类型不符");
            metadata = imported.clone();
        }
        let entry = parent.data.entry_path.as_deref().context("没有运行入口")?;
        ensure!(
            entry_kind(entry) == Some(metadata.kind)
                && parent.data.files.iter().any(|file| file.path == entry),
            "无效运行入口"
        );
        let root = tempfile::Builder::new()
            .prefix("game-launcher-")
            .tempdir()?;
        self.write_originals(&parent.data.files, root.path())?;
        Ok(RuntimeCopy {
            root,
            resource: resource.into(),
            parent,
            metadata,
        })
    }

    pub fn review_copy(&self, copy: &RuntimeCopy) -> Result<CopyReview> {
        let (tree, _) = copy.snapshot()?;
        let original: Tree = copy
            .parent
            .data
            .files
            .iter()
            .map(|f| (f.path.clone(), f.object_id.clone()))
            .collect();
        let fingerprint = copy.fingerprint(&tree)?;
        let trusted = self.has_local_trust(&fingerprint)?;
        Ok(CopyReview {
            metadata: copy.metadata.clone(),
            entry: copy.entry().into(),
            fingerprint,
            trusted: trusted && tree.contains_key(copy.entry()),
            added: tree
                .keys()
                .filter(|p| !original.contains_key(*p))
                .cloned()
                .collect(),
            removed: original
                .keys()
                .filter(|p| !tree.contains_key(*p))
                .cloned()
                .collect(),
            modified: tree
                .iter()
                .filter(|(p, id)| original.get(*p).is_some_and(|old| old != *id))
                .map(|(p, _)| p.clone())
                .collect(),
        })
    }

    /// Save reviewed edits. New files must be explicitly selected as dependencies
    /// so that unrelated runtime output stays local even under unfamiliar names.
    pub fn save_personal_version(
        &mut self,
        copy: &RuntimeCopy,
        reviewed: &str,
        new_dependencies: &[&str],
    ) -> Result<String> {
        let (tree, objects) = copy.snapshot()?;
        ensure!(
            copy.fingerprint(&tree)? == reviewed,
            "副本已变化，请重新确认"
        );
        let mut data = copy.parent.data.clone();
        let mut included: std::collections::BTreeSet<_> =
            data.files.iter().map(|f| f.path.as_str()).collect();
        for &path in new_dependencies {
            ensure!(
                tree.contains_key(path) && !input::private_path(path) && included.insert(path),
                "无效新增依赖 {path}"
            );
        }
        data.files = tree
            .into_iter()
            .filter(|(path, _)| included.contains(path.as_str()) && !input::private_path(path))
            .map(|(path, object_id)| FileRef { path, object_id })
            .collect();
        ensure!(
            data.files.iter().any(|file| file.path == copy.entry()),
            "不能保存本机入口"
        );
        check_files(data.files.iter().map(|file| file.path.as_str()))?;
        let mut original = copy.parent.data.files.clone();
        original.sort_by(|a, b| a.path.cmp(&b.path));
        ensure!(data.files != original, "没有可保存的修改");
        data.parent_id = Some(copy.parent.id.clone());
        data.personal = true;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        store_objects(&tx, &data.files, &objects)?;
        let id = Self::insert_version(&tx, &copy.resource, copy.metadata.kind, &data)?;
        tx.commit()?;
        Ok(id)
    }

    /// Rebuild from the parent without overwriting the active working tree.
    pub fn restore_parent_copy(&self, copy: &RuntimeCopy) -> Result<RuntimeCopy> {
        let id = copy
            .parent
            .data
            .parent_id
            .as_deref()
            .context("没有父版本")?;
        self.create_runtime_copy(&copy.resource, id)
    }

    /// Call only after the player confirms the displayed fingerprint.
    pub fn confirm_copy(&self, copy: &RuntimeCopy, reviewed: &str) -> Result<()> {
        let review = self.review_copy(copy)?;
        ensure!(!review.removed.contains(&review.entry), "运行副本缺少入口");
        ensure!(review.fingerprint == reviewed, "副本已变化，请重新确认");
        self.0.execute(
            "INSERT OR IGNORE INTO local_cheat_trust VALUES (?1)",
            [reviewed],
        )?;
        Ok(())
    }

    pub fn revoke_trust(&self, fingerprint: &str) -> Result<()> {
        self.0.execute(
            "DELETE FROM local_cheat_trust WHERE fingerprint=?1",
            [fingerprint],
        )?;
        Ok(())
    }

    /// Recheck immediately before opening. A previously displayed review can be stale.
    pub fn verified_entry(&self, copy: &RuntimeCopy) -> Result<PathBuf> {
        let review = self.review_copy(copy)?;
        ensure!(review.trusted, "当前运行副本尚未在本机确认");
        Ok(copy.directory().join(review.entry))
    }
}
