use shed_proto::{Color, Line, Run, ScreenUpdate};

pub(crate) fn screen_updates() -> [ScreenUpdate; 2] {
    let plain = |text: &str| Run {
        text: text.into(),
        fg: None,
        bg: None,
        bold: false,
        italic: false,
        underline: false,
        inverse: false,
    };
    let ok = Run {
        fg: Some(Color::Index(2)),
        bold: true,
        ..plain("ok")
    };
    let first = ScreenUpdate {
        seq: 41,
        full: true,
        rows: 2,
        cols: 40,
        cursor: [1, 2],
        scrollback: 120,
        lines: vec![
            Line {
                row: 0,
                runs: vec![ok, plain(" 12 tests")],
            },
            Line {
                row: 1,
                runs: vec![plain("$")],
            },
        ],
    };
    let typed = Run {
        bg: Some(Color::Rgb([40, 40, 40])),
        ..plain("make")
    };
    let next = ScreenUpdate {
        seq: 44,
        full: false,
        cursor: [1, 6],
        lines: vec![Line {
            row: 1,
            runs: vec![plain("$ "), typed],
        }],
        ..first.clone()
    };
    [first, next]
}
