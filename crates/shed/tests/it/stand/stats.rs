use shed_host::runner::Run;

use super::says;

const SWAP: &str = "total = 2048.00M  used = 512.00M  free = 1536.00M  (encrypted)";

fn value(key: &str) -> Option<&'static str> {
    Some(match key {
        "vm.loadavg" => "{ 1.50 1.25 1.00 }",
        "kern.memorystatus_level" => "60",
        "vm.swapusage" => SWAP,
        "kern.boottime" => "{ sec = 1762000000, usec = 5 } Sat Nov  1 12:26:40 2025",
        "hw.memsize" => "34359738368",
        "kern.memorystatus_vm_pressure_level" => "1",
        _ => return None,
    })
}

pub fn sysctl(run: &Run) -> i32 {
    let values: Option<Vec<_>> = run.args[1..].iter().map(|k| value(k)).collect();
    values.map_or(1, |v| says(&run.line, &(v.join("\n") + "\n")))
}

pub fn vm_stat(run: &Run) -> i32 {
    let text = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
                Swapins:                               1000.\n\
                Swapouts:                              2000.\n";
    says(&run.line, text)
}

pub fn df(run: &Run) -> i32 {
    let text = "Filesystem 1024-blocks      Used Available Capacity  Mounted on\n\
                /dev/disk3s5 971350180 500000000 471350180    52%    /\n";
    says(&run.line, text)
}
