wire: slot.limits
params: SlotLimits
on: machine
script: refused

Sets how many heavy commands run at once and per kind, kept in `slots.json` beside the state file; unset is 3 and no kind limit.
A raised limit admits the waiting at once; a lowered one ends no running slot.
