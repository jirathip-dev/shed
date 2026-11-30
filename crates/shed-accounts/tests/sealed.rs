use std::fmt::{Debug, Display};

trait Lacks<A> {
    const NONE: () = ();
}

enum Shown {}
enum Printed {}
enum Sent {}
enum Copied {}

impl<T> Lacks<()> for T {}
impl<T: Debug> Lacks<Shown> for T {}
impl<T: Display> Lacks<Printed> for T {}
impl<T: serde::Serialize> Lacks<Sent> for T {}
impl<T: Clone> Lacks<Copied> for T {}

#[test]
fn a_token_has_no_debug_display_serialize_or_clone() {
    let () = <shed_accounts::Token as Lacks<_>>::NONE;
}
