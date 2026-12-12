use crate::input::Input;
use crate::proto::{AccountMoves, Stayed};

pub(crate) async fn moves(inputs: Vec<(String, Result<Input, String>)>) -> AccountMoves {
    let mut moves = AccountMoves::default();
    for (terminal, input) in inputs {
        match input {
            Ok(input) => match input.write().await {
                Ok(()) => moves.moved.push(terminal),
                Err(why) => moves.stayed.push(Stayed {
                    terminal,
                    why: why.message,
                }),
            },
            Err(why) => moves.stayed.push(Stayed { terminal, why }),
        }
    }
    moves
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use shed_core::{Size, Terminal, Wake};

    use super::*;

    fn term(cmd: &[&str]) -> Arc<Terminal> {
        let size = Size { rows: 5, cols: 40 };
        let env: [(&str, &str); 0] = [];
        Arc::new(Terminal::spawn(cmd, Path::new("/"), env, size).unwrap())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_lane_whose_write_fails_stays_and_the_others_still_move() {
        let gone = term(&["true"]);
        let until = shed_core::clock::now().checked_add(shed_core::clock::PATIENCE);
        let woke = gone.wait_until(|_| false, until).await.unwrap();
        assert_eq!(woke, Wake::Exited);
        let live = term(&["cat"]);
        let inputs = vec![
            ("gone".to_owned(), Ok(Input::Now(gone, b"x".to_vec()))),
            ("live".to_owned(), Ok(Input::Now(live, b"x".to_vec()))),
            ("named".to_owned(), Err("on named account c".to_owned())),
        ];
        let moves = moves(inputs).await;
        assert_eq!(moves.moved, ["live"]);
        let stayed: Vec<_> = moves.stayed.iter().map(|s| s.terminal.as_str()).collect();
        assert_eq!(stayed, ["gone", "named"]);
    }
}
