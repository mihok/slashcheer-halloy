//! Browser build: the channel a page reopens on.
//!
//! The browser keeps one saved layout per browser, but which channels the
//! account is in lives on the server, and another device can change it. So a
//! reload doesn't restore the saved layout: it reopens only the buffer that had
//! focus (see `Dashboard::restore`). If that's a channel, the connection
//! confirms it: once the server's own JOINs (an always-on account's channels)
//! have had time to arrive, a channel the connection still isn't in gives way
//! to the default channel. A channel pane that loses its channel later shows
//! its "not in channel" state instead (`buffer::channel`).

use std::time::Duration;

use data::Server;
use data::target;
use iced::time::Instant;

/// After registration, how long the server's own JOINs may take.
pub const SETTLE: Duration = Duration::from_secs(6);

#[derive(Debug, Default)]
pub struct LastChannel {
    /// The channel the page reopened on, until the connection confirms it.
    pending: Option<(Server, target::Channel)>,
    /// When its server's current connection completed registration.
    registered_at: Option<Instant>,
}

impl LastChannel {
    pub fn new(pending: Option<(Server, target::Channel)>) -> Self {
        Self {
            pending,
            registered_at: None,
        }
    }

    /// The reopened channel, once it's clear the connection isn't in it: its
    /// pane should show the default channel instead. `registered`: whether
    /// the server's connection has completed registration. `joined`: whether
    /// that connection is in the channel.
    pub fn step(
        &mut self,
        now: Instant,
        registered: impl Fn(&Server) -> bool,
        joined: impl Fn(&Server, &target::Channel) -> bool,
    ) -> Option<(Server, target::Channel)> {
        let (server, channel) = self.pending.as_ref()?;

        if !registered(server) {
            self.registered_at = None;
            return None;
        }

        if joined(server, channel) {
            self.pending = None;
            return None;
        }

        let since = *self.registered_at.get_or_insert(now);

        if now.duration_since(since) >= SETTLE {
            self.pending.take()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use data::isupport;

    use super::*;

    fn help() -> (Server, target::Channel) {
        (
            Server::from(Arc::<str>::from("irc")),
            target::Channel::from_str(
                "#help",
                &['#'],
                isupport::CaseMap::default(),
            ),
        )
    }

    #[test]
    fn a_channel_the_connection_is_in_stays() {
        let mut last = LastChannel::new(Some(help()));
        let t0 = Instant::now();

        assert_eq!(last.step(t0, |_| true, |_, _| false), None);
        // The server's JOIN arrives.
        assert_eq!(last.step(t0 + SETTLE / 2, |_| true, |_, _| true), None);
        // Settled for good: parting it later doesn't move the pane.
        assert_eq!(last.step(t0 + SETTLE * 2, |_| true, |_, _| false), None);
    }

    #[test]
    fn a_channel_the_connection_isnt_in_gives_way_once_settled() {
        let mut last = LastChannel::new(Some(help()));
        let t0 = Instant::now();

        // Not connected yet: the wait starts at registration.
        assert_eq!(last.step(t0, |_| false, |_, _| false), None);
        let t1 = t0 + SETTLE * 3;
        assert_eq!(last.step(t1, |_| true, |_, _| false), None);
        assert_eq!(last.step(t1 + SETTLE / 2, |_| true, |_, _| false), None);
        assert_eq!(
            last.step(t1 + SETTLE, |_| true, |_, _| false),
            Some(help())
        );
        assert_eq!(last.step(t1 + SETTLE * 2, |_| true, |_, _| false), None);
    }

    #[test]
    fn nothing_to_confirm() {
        let mut last = LastChannel::new(None);

        assert_eq!(
            last.step(Instant::now() + SETTLE, |_| true, |_, _| false),
            None
        );
    }
}
