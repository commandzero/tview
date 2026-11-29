# Elasticsearch integration fixture

Run from the repository root with the [pinned development
toolchain](../../../rust-toolchain.toml) installed and a local Docker engine:

```sh
bash scripts/preflight.sh elasticsearch
# With a local Podman engine or a Podman machine:
TVIEW_CONTAINER_ENGINE=podman bash scripts/preflight.sh elasticsearch
```

The shared local and CI runner starts Elasticsearch 9.1.0 in a disposable
container with a dynamically assigned IPv4 loopback port. It supplies its own
endpoint, waits for cluster health, and seeds synthetic indices, mappings, and a
data stream before running the ignored live suite. Use a local engine because
the tests connect to the runner's loopback address.

The runner prints service logs on failure and removes its container and anonymous
volumes when it exits, including on interrupt or termination. If the process is
forcibly killed or the engine becomes unavailable, inspect the container list
and remove only the orphaned fixture with `docker rm -f -v <container-id>` or
`podman rm -f -v <container-id>`.
