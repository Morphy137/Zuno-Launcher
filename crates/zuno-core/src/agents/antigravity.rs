//! Live Antigravity sessions from the same local conversation metadata as Agent usage.

use std::{collections::HashMap, path::Path};

use super::{
    Agent,
    sessions::{Session, Sessions},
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
            session.project = log.project;
            session.title =
                if session.project.is_empty() { Agent::Antigravity.name().to_owned() } else { session.project.clone() };
            session.model = log.model;
            session.helpers = log.helpers;
            session.updated = log.updated;
            if log.completed {
                session.finish(log.updated);
            } else if !log.working {
                // A timeout, cancellation or error must never trigger a completion notification.
                session.interrupt(log.updated);
            }
            self.turns.insert(log.id, (start, session.finished));
            found.push(session);
        }
        found
    }
}
