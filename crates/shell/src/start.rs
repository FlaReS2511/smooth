//! The Start menu of Windows, when it opens although the key is ours. The keyboard hook hears nothing while a program that
//! runs as administrator is in front, and some games see to it that nobody else hears their keys. But Windows tells
//! everybody which window comes to the front, its own Start too. Then that one is closed and ours takes its place. Theirs is
//! transparent all the while (`platform/veil.rs`), so that it is not seen for a moment.
use crate::app::{App, Tick};
use crate::state::What;
use smooth_platform::{keys, taskbar, veil, wins};
use std::time::{Duration, Instant};

/// Ours and theirs opened so close to each other that it was one press of the key.
const TOGETHER: Duration = Duration::from_millis(800);
/// Ours closed because theirs came, not for another reason some time ago.
const JUST_NOW: Duration = Duration::from_millis(500);
/// Theirs comes to the front before it can be seen, and takes a moment to go.
const TRIES: u32 = 45;
/// Milliseconds between two looks at it. Somebody has pressed a key and is waiting.
const LOOKS: u64 = 10;

/// What comes after theirs is gone. Ours can be seen by then, but Windows gives the keyboard to nobody else before that.
struct Next {
    ours: bool,
    /// Theirs has been told to close. Before it is open all the way it would not listen.
    /// Once it is gone, a program that runs as administrator is in front again, and nobody takes the keyboard from it
    /// without this.
    told: Option<keys::Right>,
}
#[derive(Default)]
pub struct Theirs {
    /// When our Start opened.
    came: Option<Instant>,
    /// When it closed, and how long it had been open.
    went: Option<(Instant, Duration)>,
    next: Option<Next>,
    tries: u32,
    /// It would not go, so it can be seen until something else is in front.
    stays: bool,
}
impl Theirs {
    pub fn opened(&mut self) {
        self.came = Some(Instant::now());
    }
    pub fn closed(&mut self) {
        self.went = self.came.take().map(|t| (Instant::now(), t.elapsed()));
    }
    /// Is ours open already, but without the keyboard?
    pub fn waits(&self) -> bool {
        self.next.as_ref().is_some_and(|n| n.ours)
    }
    /// How long ours had been open when theirs came.
    fn ours(&self) -> Option<Duration> {
        self.came.map(|t| t.elapsed()).or(self.went.filter(|w| w.0.elapsed() < JUST_NOW).map(|w| w.1))
    }
}
/// Ours was there already, so the key was meant to close it.
fn meant_to_close(ours: Option<Duration>) -> bool {
    ours.is_some_and(|t| t >= TOGETHER)
}

impl App {
    /// Does ours open wherever theirs would?
    fn replaces_start(&self) -> bool {
        !self.run.trial && !self.run.hands_off && self.st.cfg.general.win_key && !self.st.cfg.search.windows_start
    }
    /// Theirs is not to be seen while ours takes its place.
    pub fn veil_start(&self) {
        if !self.run.hands_off {
            veil::start(self.replaces_start());
        }
    }
    /// The window of theirs is there. That is a while before it is open and has the keyboard.
    pub fn start_comes(&mut self) {
        if self.replaces_start() && self.theirs.next.is_none() {
            self.instead_of_theirs();
            self.replace_start();
        }
    }
    fn instead_of_theirs(&mut self) {
        let ours = !meant_to_close(self.theirs.ours());
        (self.theirs.next, self.theirs.tries) = (Some(Next { ours, told: None }), 0);
        // Theirs takes a while to go, and cannot be seen. If ours is there from the same press, it is about to close.
        if ours && self.panel() != Some(&What::Start) {
            self.open(What::Start, Some(self.here()), None);
        }
    }
    /// Another window came to the front, or it is time for another look.
    pub fn replace_start(&mut self) {
        if !self.replaces_start() || self.theirs.next.is_none() && !wins::start_host(wins::foreground()) {
            self.theirs.tries = 0;
            if std::mem::take(&mut self.theirs.stays) {
                self.veil_start();
            }
            return;
        }
        let open = wins::start_open();
        if let Some(next) = self.theirs.next.take_if(|n| n.told.is_some() && !open) {
            if next.ours {
                match self.shown.panel.as_ref().filter(|p| p.what == What::Start).map(|p| p.monitor) {
                    Some(monitor) => self.take_keyboard(monitor),
                    // It lost the keyboard to theirs, and closed.
                    None => self.open(What::Start, Some(self.here()), None),
                }
            }
            self.theirs.tries = 0;
            // Its process may have started anew, with a window that can be seen.
            self.veil_start();
        } else if self.theirs.tries >= TRIES {
            // Their search may have the keyboard without being seen, when nobody else wants it.
            if self.theirs.next.take().is_some_and(|n| n.ours) && self.panel() == Some(&What::Start) {
                self.close(false);
            }
            // Nobody should sit in front of a menu that has the keyboard and cannot be seen.
            if !std::mem::replace(&mut self.theirs.stays, true) {
                veil::start(false);
            }
        } else {
            self.theirs.tries += 1;
            if open {
                if self.theirs.next.is_none() {
                    self.instead_of_theirs();
                }
                if let Some(next) = self.theirs.next.as_mut().filter(|n| n.told.is_none()) {
                    next.told = Some(keys::Right::earn());
                    taskbar::close_start();
                }
            }
            self.after(Tick::Start, LOOKS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_opens_ours_and_closes_it_again() {
        let mut t = Theirs::default();
        assert!(!meant_to_close(t.ours()));
        // Both came from one press: ours stays, even if theirs has closed it.
        t.opened();
        assert!(t.ours().is_some() && !meant_to_close(t.ours()));
        t.closed();
        assert!(t.ours().is_some() && !meant_to_close(t.ours()));
        // It had been there for long.
        t.went = Some((Instant::now(), Duration::from_secs(3)));
        assert!(meant_to_close(t.ours()));
        t.went = Instant::now().checked_sub(JUST_NOW).map(|w| (w, Duration::from_secs(3)));
        assert!(!meant_to_close(t.ours()), "closed for another reason");
    }
}
