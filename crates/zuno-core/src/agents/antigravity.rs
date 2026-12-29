//! Live Antigravity sessions from the same local conversation metadata as Agent usage.

use std::{collections::HashMap, path::Path};

use super::{
    Agent,
    sessions::{Session, Sessions, State},
};

/// Includes the longest period a step can stay active, plus time to report its interruption.
const RECENT: i64 = 31 * 60;

#[derive(Default)]
pub struct Reader {
    logs: crate::antigravity::Reader,
    turns: HashMap<String, (i64, Option<i64>)>,
}

impl Reader {
    pub fn read(&mut self, root: &Path, now: i64) -> Sessions {
        let mut found = Sessions::default();
        let previous = std::mem::take(&mut self.turns);
        for log in self.logs.read(root, now - RECENT, now, false) {
            // The file tells when the last step ran. Keep the first observed step as the
            // start while the turn is running and when its final step is read again.
            let start = previous
                .get(&log.id)
                .filter(|(_, end)| end.is_none_or(|at| at == log.updated))
                .map_or(log.updated, |(start, _)| *start);
            let mut session = Session::new(Agent::Antigravity, &log.id, "", start);
            session.set_title(self.logs.title(&log.id).unwrap_or(&log.project));
            session.project = log.project;
            session.model = log.model;
            session.helpers = log.helpers;
            session.updated = log.updated;
            if log.completed {
                session.finish(log.updated);
            } else if !log.working {
                // A timeout, cancellation or error must never trigger a completion notification.
                session.interrupt(log.updated);
            } else if log.waiting {
                session.state = State::Waiting;
            }
            self.turns.insert(log.id, (start, session.finished));
            found.push(session);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_for_input_is_not_a_permission_channel() {
        let dir = crate::fsutil::TempDir::new("agents-antigravity-waiting");
        let root = dir.0.join("conversations");
        crate::antigravity::fixture(&root, 1700000000);
        let db = rusqlite::Connection::open(root.join("test.db")).unwrap();
        db.execute("UPDATE steps SET status=9", []).unwrap();
        let mut reader = Reader::default();
        let found = reader.read(&root, 1700000001);
        let session = found.get(Agent::Antigravity, "test").unwrap();
        assert_eq!(session.state, State::Waiting);
        assert!(session.request.is_none());
        assert!(session.finished.is_none());
    }

    #[test]
    fn refreshes_the_root_title_without_new_steps() {
        let dir = crate::fsutil::TempDir::new("agents-antigravity-titles");
        let root = dir.0.join("conversations");
        crate::antigravity::fixture(&root, 1700000000);
        let db = rusqlite::Connection::open(dir.0.join("conversation_summaries.db")).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE conversation_summaries(conversation_id TEXT, parent_conversation_id TEXT, title TEXT);
             INSERT INTO conversation_summaries VALUES ('test','parent','Helper'),('parent',NULL,'Original');",
        )
        .unwrap();
        let mut reader = Reader::default();
        for name in ["Original", "Renamed"] {
            db.execute("UPDATE conversation_summaries SET title=? WHERE conversation_id='parent'", [name]).unwrap();
            let found = reader.read(&root, 1700000000);
            assert_eq!(found.get(Agent::Antigravity, "parent").unwrap().title, name);
        }
    }
}
