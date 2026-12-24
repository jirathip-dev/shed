use crate::drivers::stream::Wire;

type MakeWire = fn() -> Box<dyn Wire>;
include!(concat!(env!("OUT_DIR"), "/wires.rs"));

pub(crate) fn wire(name: &str) -> Option<Box<dyn Wire>> {
    WIRES.iter().find(|w| w.0 == name).map(|w| (w.1)())
}
