use shed_proto::{Cost, Money, Price, Spend, SpendSource, Tokens};

fn tokens(input: u64, cache_read: u64, cache_write: u64, output: u64) -> Tokens {
    Tokens {
        input,
        cache_read,
        cache_write,
        output,
    }
}

fn usd(amount: f64) -> Money {
    Money {
        amount,
        currency: "USD".to_owned(),
    }
}

#[test]
fn a_price_charges_each_kind_per_million() {
    let price = Price {
        currency: "USD".to_owned(),
        input: 3.0,
        cache_read: 0.5,
        cache_write: 7.0,
        output: 11.0,
    };
    let one = |t| price.of(t).amount;
    assert_eq!(price.of(tokens(2_000_000, 0, 0, 0)), usd(6.0));
    assert_eq!(one(tokens(0, 4_000_000, 0, 0)).to_bits(), 2.0_f64.to_bits());
    assert_eq!(
        one(tokens(0, 0, 3_000_000, 0)).to_bits(),
        21.0_f64.to_bits()
    );
    assert_eq!(
        one(tokens(0, 0, 0, 1_000_000)).to_bits(),
        11.0_f64.to_bits()
    );
    assert_eq!(
        one(tokens(2_000_000, 4_000_000, 3_000_000, 1_000_000)).to_bits(),
        40.0_f64.to_bits()
    );
    let capped = one(tokens(u64::MAX, 0, 0, 0));
    assert_eq!(
        capped.to_bits(),
        (f64::from(u32::MAX) * 3.0 / 1e6).to_bits()
    );
}

#[test]
fn bug_852_a_spend_adds_within_its_month_and_restarts_on_the_next() {
    let start = Spend::new(
        "2026-11",
        tokens(1, 2, 3, 4),
        Some(usd(1.0)),
        SpendSource::Balance,
    );
    let same = start
        .clone()
        .plus("2026-11", tokens(10, 0, 0, 0), Some(usd(f64::MAX)));
    assert_eq!(same.tokens, tokens(11, 2, 3, 4));
    assert_eq!(same.cost, Cost::of(Some(usd(f64::MAX))));
    assert_eq!(
        (same.month.as_str(), same.source),
        ("2026-11", SpendSource::Balance)
    );
    let next = start.plus("2026-12", tokens(5, 0, 0, 0), None);
    assert_eq!(next.tokens, tokens(5, 0, 0, 0));
    assert_eq!(
        (next.month.as_str(), next.cost),
        ("2026-12", Cost::of(None))
    );
}

#[test]
fn the_month_takes_usage_unless_it_has_no_tokens_or_is_older() {
    let spend = |month: &str, input: u64, source| {
        Spend::new(month, tokens(input, 0, 0, 0), Some(usd(1.0)), source)
    };
    let used = spend("2026-12", 9, SpendSource::Usage);
    let fell = spend("2026-12", 0, SpendSource::Balance);
    let pick = |s: Option<&Spend>, f: Option<&Spend>| {
        Spend::of_month(s.cloned(), f.cloned()).map(|x| (x.month, x.source))
    };
    let usage = Some(("2026-12".to_owned(), SpendSource::Usage));
    let balance = Some(("2026-12".to_owned(), SpendSource::Balance));
    assert_eq!(pick(Some(&used), Some(&fell)), usage);
    assert_eq!(
        pick(Some(&spend("2026-12", 0, SpendSource::Usage)), Some(&fell)),
        balance
    );
    assert_eq!(
        pick(Some(&spend("2026-11", 9, SpendSource::Usage)), Some(&fell)),
        balance
    );
    let later = pick(Some(&spend("2027-01", 0, SpendSource::Usage)), Some(&fell));
    assert_eq!(later, Some(("2027-01".to_owned(), SpendSource::Usage)));
    assert_eq!(pick(Some(&used), None), usage);
    assert_eq!(pick(None, Some(&fell)), balance);
    assert_eq!(pick(None, None), None);
}
