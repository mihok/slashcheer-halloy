//! Channel panes that a connection never joined.
//!
//! The dashboard layout is saved and restored (in the browser, on every
//! reload), so a pane can come back for a channel this connection isn't in:
//! the account left it from another client, or this client never saw the
//! server's JOIN. Such a pane shows "not in channel" with no nicknames and no
//! tab. Once a connection has settled, each such pane's own channel is joined,
//! once: the server (or the slashcheer gate, for a channel the account is still
//! in) answers with the JOIN, and the pane comes back as it was.
//!
//! A channel this connection has been in is left alone: a pane that stays open
//! after the user parts it is the user's doing.

use std::time::Duration;

use data::Server;
use data::target;
use hashbrown::{HashMap, HashSet};
use iced::time::Instant;

/// After registration, how long to wait for the server's own JOINs (a
/// bouncer's or always-on account's channels) before joining a pane's channel.
/// Longer than the gate's JOIN_AGAIN_AFTER_MS, so a JOIN the client did get but
/// lost track of is replayed.
pub const SETTLE: Duration = Duration::from_secs(6);

#[derive(Debug, Default)]
pub struct Restored {
    /// When each server's current connection completed registration.
    registered: HashMap<Server, Instant>,
    /// Channels the current connection has been in, or has joined for a pane.
    seen: HashSet<(Server, target::Channel)>,
}

impl Restored {
    /// The channels to join now. `panes`: the channel of every channel pane.
    /// `registered`: whether the server's connection has completed
    /// registration. `joined`: whether that connection is in the channel.
    pub fn step<'a>(
        &mut self,
        now: Instant,
        panes: impl IntoIterator<Item = (&'a Server, &'a target::Channel)>,
        registered: impl Fn(&Server) -> bool,
        joined: impl Fn(&Server, &target::Channel) -> bool,
    ) -> Vec<(Server, target::Channel)> {
        let mut joins = vec![];

        for (server, channel) in panes {
            if !registered(server) {
                // A new connection starts over.
                self.registered.remove(server);
                self.seen.retain(|(s, _)| s != server);
                continue;
            }

            let since = *self.registered.entry(server.clone()).or_insert(now);
            let key = (server.clone(), channel.clone());

            if joined(server, channel) {
                self.seen.insert(key);
            } else if !self.seen.contains(&key)
                && now.duration_since(since) >= SETTLE
            {
                self.seen.insert(key);
                joins.push((server.clone(), channel.clone()));
            }
        }

        joins
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use data::isupport;

    use super::*;

    fn channel(name: &str) -> target::Channel {
        target::Channel::from_str(name, &['#'], isupport::CaseMap::default())
    }

    fn server() -> Server {
        Server::from(Arc::<str>::from("irc"))
    }

    #[test]
    fn joins_a_restored_panes_channel_once() {
        let server = server();
        let help = channel("#help");
        let general = channel("#general");
        let panes = [(&server, &help), (&server, &general), (&server, &help)];
        let joined = |_: &Server, c: &target::Channel| *c == general;
        let mut restored = Restored::default();
        let t0 = Instant::now();

        // Nothing while the server's own JOINs may still be coming.
        assert!(restored.step(t0, panes, |_| true, joined).is_empty());
        assert!(
            restored
                .step(t0 + SETTLE / 2, panes, |_| true, joined)
                .is_empty()
        );

        // Then the pane's own channel is joined, once.
        assert_eq!(
            restored.step(t0 + SETTLE, panes, |_| true, joined),
            vec![(server.clone(), help.clone())]
        );
        assert!(
            restored
                .step(t0 + SETTLE * 3, panes, |_| true, joined)
                .is_empty()
        );
    }

    #[test]
    fn a_channel_the_connection_was_in_is_left_alone() {
        let server = server();
        let help = channel("#help");
        let panes = [(&server, &help)];
        let mut restored = Restored::default();
        let t0 = Instant::now();

        // Joined, then parted by the user: the pane stays as it is.
        restored.step(t0, panes, |_| true, |_, _| true);
        assert!(
            restored
                .step(t0 + SETTLE * 2, panes, |_| true, |_, _| false)
                .is_empty()
        );

        // A new connection starts over.
        restored.step(t0 + SETTLE * 3, panes, |_| false, |_, _| false);
        let t1 = t0 + SETTLE * 4;
        restored.step(t1, panes, |_| true, |_, _| false);
        assert_eq!(
            restored.step(t1 + SETTLE, panes, |_| true, |_, _| false),
            vec![(server, help)]
        );
    }
}
