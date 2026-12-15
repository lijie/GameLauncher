//! Favourite authors: a player's search and ordering preference.
//!
//! A favourite records the author's name, homepage, website, a rating and notes. It only orders
//! resources and feeds the Agent prompt text. It never grants trust, proves compatibility, changes
//! a default or associates a game. The homepage is part of the identity, so two authors with the
//! same name but different pages stay separate records.
use super::Library;
use super::catalog::Metadata;
use super::packages::digest;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// Version 17: favourite authors, shared through Drive like resources but never trust.
pub(super) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE cheat_authors (
            id TEXT PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            homepage TEXT NOT NULL DEFAULT '',
            website TEXT NOT NULL DEFAULT '',
            rating INTEGER NOT NULL DEFAULT 0,
            notes TEXT NOT NULL DEFAULT '',
            position INTEGER NOT NULL DEFAULT 0,
            deleted INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX cheat_authors_order ON cheat_authors(position, id);
         PRAGMA user_version = 17;",
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FavoriteAuthor {
    /// Stable across devices: derived from the name and homepage.
    pub id: String,
    pub name: String,
    pub homepage: String,
    pub website: String,
    /// 0 to 5 stars. Only shown and carried into the prompt text.
    pub rating: u8,
    pub notes: String,
    /// Explicit preference order; lower comes first.
    pub position: i64,
    /// Resources in the library from this author. Derived, never synced.
    pub count: usize,
}

fn folded(value: &str) -> String {
    value.trim().to_lowercase()
}

/// The homepage as identity: trimmed, case-folded and without trailing slashes, so the same page
/// written "https://Rose.example/" and "https://rose.example" is one author.
fn homepage_key(homepage: &str) -> String {
    folded(homepage).trim_end_matches('/').to_owned()
}

/// The same name and homepage produce the same ID on every device, so two devices favouriting
/// the same author converge. `valid_id` wants exactly 32 lowercase hex characters.
pub fn author_id(name: &str, homepage: &str) -> String {
    digest(format!("cheat-author\n{}\n{}", folded(name), homepage_key(homepage)).as_bytes())
        .chars()
        .take(32)
        .collect()
}

impl FavoriteAuthor {
    /// Whether a resource's metadata belongs to this author. A favourite without a homepage
    /// matches by name alone. Folding matches the identity hash, so "Alice" and "alice " agree.
    pub fn matches(&self, metadata: &Metadata) -> bool {
        let homepage = homepage_key(&self.homepage);
        folded(&self.name) == folded(&metadata.author)
            && (homepage.is_empty() || homepage == homepage_key(&metadata.author_url))
    }
}

/// Where a resource sits in the player's order: the index of the first matching favourite, or
/// none when no favourite claims it.
pub fn rank(authors: &[FavoriteAuthor], metadata: &Metadata) -> Option<usize> {
    authors.iter().position(|author| author.matches(metadata))
}

impl Library {
    /// Start a favourite, or bring back one cancelled earlier. Adding the same name and homepage
    /// twice is one record that keeps the notes and order already stored.
    pub fn favorite_author(&mut self, name: &str, homepage: &str) -> Result<String> {
        let name = name.trim();
        ensure!(!name.is_empty(), "请填写作者名称");
        let id = author_id(name, homepage);
        self.0.execute(
            "INSERT INTO cheat_authors(id, name, homepage, position)
             VALUES (?1, ?2, ?3,
                 (SELECT coalesce(max(position), -1) + 1 FROM cheat_authors))
             ON CONFLICT(id) DO UPDATE SET deleted = 0",
            params![id, name, homepage.trim()],
        )?;
        Ok(id)
    }

    /// The website, rating and notes. The name and homepage are the record's identity, so
    /// changing them means cancelling and favouriting again.
    pub fn update_favorite_author(
        &mut self,
        id: &str,
        website: &str,
        rating: u8,
        notes: &str,
    ) -> Result<()> {
        ensure!(rating <= 5, "评价为 0 到 5 星");
        ensure!(
            self.0.execute(
                "UPDATE cheat_authors SET website = ?2, rating = ?3, notes = ?4
                 WHERE id = ?1 AND deleted = 0",
                params![id, website.trim(), rating, notes.trim()],
            )? == 1,
            "找不到收藏作者"
        );
        Ok(())
    }

    /// Cancelling keeps a deletion marker, so a device that was offline cannot bring it back.
    pub fn remove_favorite_author(&mut self, id: &str) -> Result<()> {
        ensure!(
            self.0.execute(
                "UPDATE cheat_authors SET deleted = 1 WHERE id = ?1 AND deleted = 0",
                [id],
            )? == 1,
            "找不到收藏作者"
        );
        Ok(())
    }

    /// Move one favourite up (`direction` < 0) or down (> 0). At the end it stays put.
    pub fn move_favorite_author(&mut self, id: &str, direction: i64) -> Result<()> {
        let authors = self.favorite_authors()?;
        let index = authors
            .iter()
            .position(|author| author.id == id)
            .context("找不到收藏作者")?;
        let target = match direction.signum() {
            -1 => index.checked_sub(1),
            1 => (index + 1 < authors.len()).then_some(index + 1),
            _ => None,
        };
        let Some(target) = target else { return Ok(()) };
        let (a, b) = (&authors[index], &authors[target]);
        let tx = self.0.unchecked_transaction()?;
        if a.position == b.position {
            // Two devices added favourites independently and both landed on one position.
            // Renumber the whole visible list in its displayed order after the move, so the
            // move is always visible and no duplicate positions remain.
            let mut order: Vec<&FavoriteAuthor> = authors.iter().collect();
            order.swap(index, target);
            for (position, author) in order.iter().enumerate() {
                tx.execute(
                    "UPDATE cheat_authors SET position = ?2 WHERE id = ?1",
                    params![author.id, position as i64],
                )?;
            }
        } else {
            tx.execute(
                "UPDATE cheat_authors SET position = ?2 WHERE id = ?1",
                params![a.id, b.position],
            )?;
            tx.execute(
                "UPDATE cheat_authors SET position = ?2 WHERE id = ?1",
                params![b.id, a.position],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Favourites in the player's order, each with how many resources it matches.
    pub fn favorite_authors(&self) -> Result<Vec<FavoriteAuthor>> {
        let mut resources = self
            .0
            .prepare("SELECT metadata FROM cheat_resources WHERE deleted = 0")?;
        let resources: Vec<String> = resources
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let resources: Vec<Metadata> = resources
            .iter()
            .map(|raw| serde_json::from_str(raw))
            .collect::<serde_json::Result<_>>()?;
        let mut query = self.0.prepare(
            "SELECT id, name, homepage, website, rating, notes, position
             FROM cheat_authors WHERE deleted = 0 ORDER BY position, id",
        )?;
        let mut authors: Vec<FavoriteAuthor> = query
            .query_map([], |row| {
                Ok(FavoriteAuthor {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    homepage: row.get(2)?,
                    website: row.get(3)?,
                    rating: row.get(4)?,
                    notes: row.get(5)?,
                    position: row.get(6)?,
                    count: 0,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        for author in &mut authors {
            author.count = resources.iter().filter(|m| author.matches(m)).count();
        }
        Ok(authors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_ignores_case_space_and_trailing_slashes_but_not_the_homepage() {
        assert_eq!(
            author_id("Alice", "https://alice.example"),
            author_id(" alice ", " https://ALICE.example ")
        );
        assert_eq!(
            author_id("Alice", "https://alice.example"),
            author_id("Alice", "https://alice.example///")
        );
        assert_ne!(
            author_id("Alice", "https://alice.example"),
            author_id("Alice", "https://other.example")
        );
        assert_ne!(
            author_id("Alice", ""),
            author_id("Alice", "https://alice.example")
        );
        assert_eq!(author_id("Alice", "").len(), 32);
    }
}
