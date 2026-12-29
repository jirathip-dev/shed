use serde_json::{Map, Value};
use shed_proto::Tokens;
use tokio::time::Instant;

use super::{Driver, Failed, Lane, lost};
use crate::cloud::{Health, Way};

const GO_ON: &str = "Your connection to the model broke, which stopped your turn. It works again. \
                     Go on where you left off; if you were done, give your last answer again.";
const NOTE: &str = "the way to the model broke; shed opens it again";
const UNSURE: &str = "shed: could not find out in time whether the way to the model works";

pub(super) struct Ended {
    pub(super) stop: String,
    pub(super) error: Option<Failed>,
    pub(super) tokens: Option<Tokens>,
    pub(super) meta: Option<Map<String, Value>>,
}

#[derive(Default)]
enum Held {
    #[default]
    Nothing,
    Cut,
    Asked(Box<Ended>, Instant),
}

#[derive(Default)]
pub(crate) struct Watched {
    way: Option<Way>,
    broken: bool,
    held: Held,
    breaks: u32,
    message: usize,
}

impl Watched {
    pub(super) fn on(way: Way) -> Self {
        Self {
            breaks: way.breaks(),
            way: Some(way),
            ..Self::default()
        }
    }

    pub(super) async fn turned(&mut self) -> Health {
        match (&mut self.way, &self.held) {
            (Some(way), Held::Asked(_, asked)) => way.ruled(*asked, self.breaks).await,
            (Some(way), _) => way.turned(self.broken).await,
            (None, _) => std::future::pending().await,
        }
    }

    pub(super) fn pauses(&self) -> bool {
        self.broken || self.holds()
    }

    pub(super) fn note(&self) -> Option<String> {
        self.broken.then(|| NOTE.to_owned())
    }

    pub(super) fn turn_starts(&mut self) {
        let before = |w: &Way| w.breaks().wrapping_sub(u32::from(w.broken()));
        self.breaks = self.way.as_ref().map_or(0, before);
        self.message = 0;
    }

    pub(super) fn holds(&self) -> bool {
        !matches!(self.held, Held::Nothing)
    }

    pub(super) fn message_ends(&mut self, at: usize) {
        self.message = at;
    }

    pub(super) fn let_go(&mut self) -> bool {
        !matches!(std::mem::take(&mut self.held), Held::Nothing)
    }
}

impl Lane {
    pub(super) fn way_turned(
        &mut self,
        health: Health,
        driver: &mut impl Driver,
    ) -> Result<(), String> {
        match std::mem::take(&mut self.way.held) {
            Held::Asked(..) if health == Health::Broken && !self.ending() => self.cut(driver),
            Held::Asked(ended, _) => {
                if health == Health::Unknown {
                    self.say(UNSURE.to_owned())?;
                }
                self.close_asked(driver)?;
                self.turn_over(*ended, driver)
            }
            held => {
                self.way.held = held;
                self.way_is(health == Health::Broken);
                self.go_on(driver)
            }
        }
    }

    fn way_is(&mut self, broken: bool) {
        self.way.broken = broken;
        self.heard_now();
        if self.turns > 0 {
            self.settle();
        }
    }

    fn cut(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        self.way.held = Held::Cut;
        self.open.clear();
        let broken = self.way.way.as_ref().is_some_and(Way::broken);
        self.way_is(broken);
        self.go_on(driver)
    }

    fn go_on(&mut self, driver: &mut impl Driver) -> Result<(), String> {
        if self.way.broken || !self.way.let_go() {
            return Ok(());
        }
        self.open.clear();
        self.close_asked(driver)?;
        self.settle();
        self.reply.clear();
        self.auth_checked = 0;
        self.way.turn_starts();
        driver.prompt(GO_ON, &[])
    }

    fn ending(&self) -> bool {
        self.cancel_by.is_some() || self.restart || self.switch.is_some()
    }

    fn lost_way(&self, ended: &Ended, port: u16) -> bool {
        let now = shed_core::clock::unix_now();
        let Some(failed) = &ended.error else {
            return self.rules.limit_reply(&self.reply, now).is_none()
                && lost::in_reply(&self.reply, self.way.message, port);
        };
        let text = failed.text();
        failed.login_gone(&self.rules).is_none()
            && self.rules.limit_error(&text, now).is_none()
            && lost::in_error(&text, port)
    }

    pub(super) fn cut_off(
        &mut self,
        ended: Ended,
        driver: &mut impl Driver,
    ) -> Result<Option<Ended>, String> {
        let Some(way) = &self.way.way else {
            return Ok(Some(ended));
        };
        let moves = self.restart || self.switch.is_some();
        let over = self.turns != 1 || ended.stop == "cancelled" || moves;
        if over || !self.lost_way(&ended, way.port()) {
            return Ok(Some(ended));
        }
        if self.cancel_by.is_some() {
            self.close_asked(driver)?;
            self.cancelled();
            return Ok(None);
        }
        if way.breaks() == self.way.breaks {
            self.way.held = Held::Asked(Box::new(ended), way.ask());
            self.close_asked(driver)?;
        } else {
            self.close_asked(driver)?;
            self.cut(driver)?;
        }
        Ok(None)
    }
}
