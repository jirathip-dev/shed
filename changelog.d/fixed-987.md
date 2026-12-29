- A cloud lane no longer goes silent when its way to the model breaks in the middle of a run. shed now asks the VM every
  30 s whether the tunnel still carries requests. A tunnel that ended or hangs is ended and opened again on the same
  port, also when its old end on the VM still holds that port; shed ends only a listener that it saw carry the tunnel. A
  turn that a failed connection ended because of the break goes on once the tunnel is back; any other error ends it as
  before. A prompt sent meanwhile waits for that turn. If the tunnel stays down for 10 minutes, the lane ends with `lost
  the way to the model: …`. Each break, return and loss is a new `tunnel` event with its time, also in the session's
  transcript, and the report's note of a working lane says that shed opens the tunnel again (#987).
