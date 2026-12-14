use super::Lane;
use shed_proto::{AcpUsage, EventKind, TurnTime};

impl Lane {
    pub(super) fn clock(&mut self, waiting: bool) {
        if self.turns == 0 {
            self.timing = None;
            return;
        }
        let now = shed_core::clock::tokio_now();
        let (since, time) = self.timing.get_or_insert((now, TurnTime::default()));
        let ms = u64::try_from(now.saturating_duration_since(*since).as_millis());
        *since = now;
        let spent = if waiting || !self.asks.is_empty() || self.last.0 == "rate-limited" {
            &mut time.waiting_ms
        } else if self.open.is_empty() {
            &mut time.generating_ms
        } else {
            &mut time.tools_ms
        };
        *spent = spent.saturating_add(ms.unwrap_or(u64::MAX));
    }

    pub(super) fn count_turn(&mut self, output: Option<u64>) {
        let Some((_, mut turn)) = self.timing.take() else {
            return;
        };
        let rate = |(out, ms): (u64, u64)| out.saturating_mul(1000).checked_div(ms);
        turn.output_rate = output.and_then(|out| rate((out, turn.generating_ms)));
        if let Some(out) = output.filter(|_| turn.generating_ms > 0) {
            let (o, ms) = self.rated;
            self.rated = (o.saturating_add(out), ms.saturating_add(turn.generating_ms));
        }
        let stats = self.shown.stats.get_or_insert_default();
        let total = &mut stats.total;
        total.generating_ms = total.generating_ms.saturating_add(turn.generating_ms);
        total.tools_ms = total.tools_ms.saturating_add(turn.tools_ms);
        total.waiting_ms = total.waiting_ms.saturating_add(turn.waiting_ms);
        total.output_rate = rate(self.rated);
        (stats.turns, stats.turn) = (stats.turns.saturating_add(1), turn);
        self.emit(EventKind::Session(Box::new(self.shown.clone())));
    }

    pub(super) fn show_usage(&mut self) {
        if self.shown.usage.is_none() && self.tokens.is_some() {
            self.shown.usage = Some(AcpUsage {
                used: 0,
                size: 0,
                cost: None,
                turn: None,
                total: None,
            });
        }
        if let Some(usage) = &mut self.shown.usage {
            (usage.turn, usage.total) = (self.tokens.map(|t| t.0), self.tokens.map(|t| t.1));
            let usage = usage.clone();
            self.emit(EventKind::Usage(usage));
        }
    }
}
