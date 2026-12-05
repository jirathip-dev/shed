#![forbid(unsafe_code)]

pub mod conn;
#[cfg(feature = "fake")]
pub mod fake;
pub mod shed;
pub mod stream;

use serde::Serialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;
pub use shed_proto as proto;
use shed_proto::{AccountName, Input, Method, SendParams, Target, frame};

pub use conn::{Conn, Error, notification, once};
pub use shed::Shed;
pub use stream::{Stream, Streamed};

/// The oldest server protocol this client works against; what `hello` carries as `oldest`.
pub const MIN_PROTOCOL: u32 = 3;

fn typed<C, P, R>(calls: &C, method: Method, params: &P) -> Result<R, Error>
where
    C: Calls + ?Sized,
    P: Serialize,
    R: DeserializeOwned,
{
    conn::decode(calls.call_raw(method, conn::encode(params)?)?)
}

fn unit<C: Calls + ?Sized>(
    calls: &C,
    method: Method,
    params: &impl Serialize,
) -> Result<(), Error> {
    typed::<_, _, IgnoredAny>(calls, method, params).map(drop)
}

fn target(name: &str) -> Target {
    let name = name.to_owned();
    Target { name }
}

fn account(provider: &str, name: &str) -> AccountName {
    let (provider, name) = (provider.to_owned(), name.to_owned());
    AccountName {
        provider,
        name,
        machine: None,
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

macro_rules! calls {
    ($($call:tt)*) => {
        /// The typed calls, written once over [`Calls::call_raw`]; every error is one [`Error`].
        pub trait Calls {
            fn call_raw(&self, method: Method, params: Value) -> Result<Value, Error>;

            $($call)*
        }
    };
}

include!(concat!(env!("OUT_DIR"), "/calls.rs"));

fn to_bridge<C: Calls + ?Sized>(calls: &C, name: &str, input: &Input) -> Result<(), Error> {
    let (name, text) = (name.to_owned(), frame(input));
    calls.send(&SendParams {
        name,
        text,
        ..SendParams::default()
    })
}
