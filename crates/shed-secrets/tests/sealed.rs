use std::fmt::{Debug, Display};

trait Lacks<A> {
    const NONE: () = ();
}

enum Shown {}
enum Printed {}
enum Copied {}

impl<T> Lacks<()> for T {}
impl<T: Debug> Lacks<Shown> for T {}
impl<T: Display> Lacks<Printed> for T {}
impl<T: Clone> Lacks<Copied> for T {}

#[test]
fn a_secret_has_no_debug_display_or_clone() {
    let () = <shed_secrets::Secret as Lacks<_>>::NONE;
}
