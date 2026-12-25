- `shed run --cloud` runs an agent lane on a throwaway cloud VM: no real login on it, its calls signed by this host's
  proxy over a tunnel, its commits brought back by git before it is deleted. Off until `[cloud] enabled = true`
  (#896, #897, #898).
