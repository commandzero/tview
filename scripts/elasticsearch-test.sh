#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
# shellcheck source=scripts/tools-versions.sh
source scripts/tools-versions.sh

engine=${TVIEW_CONTAINER_ENGINE:-docker}
case "$engine" in
  docker|podman) ;;
  *) echo 'TVIEW_CONTAINER_ENGINE must be docker or podman' >&2; exit 2 ;;
esac

container=$("$engine" create --publish 127.0.0.1::9200 \
  --env discovery.type=single-node --env xpack.security.enabled=false \
  --env 'ES_JAVA_OPTS=-Xms512m -Xmx512m' \
  docker.elastic.co/elasticsearch/elasticsearch:9.1.0)
cleanup() {
  local status=$?
  trap - EXIT
  if [ "$status" -ne 0 ]; then
    "$engine" logs "$container" >&2 || true
  fi
  if ! "$engine" rm -f -v "$container" >/dev/null; then
    echo "Failed to remove Elasticsearch fixture $container" >&2
    if [ "$status" -eq 0 ]; then status=1; fi
  fi
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

echo "Starting Elasticsearch fixture $container"
"$engine" start "$container" >/dev/null
address=$("$engine" port "$container" 9200/tcp)
if [[ ! "$address" =~ ^127\.0\.0\.1:[0-9]+$ ]]; then
  echo "Expected a loopback-only Elasticsearch port, got: $address" >&2
  exit 1
fi
export TVIEW_ELASTICSEARCH_URL="http://$address"
export NO_PROXY=127.0.0.1 no_proxy=127.0.0.1

for ((attempt=1; ; attempt++)); do
  if curl --noproxy '*' --max-time 2 -fsS \
    "$TVIEW_ELASTICSEARCH_URL/_cluster/health?wait_for_status=yellow&timeout=1s" >/dev/null 2>&1; then
    break
  fi
  if [ "$attempt" -eq 90 ]; then
    echo 'Elasticsearch fixture failed to reach yellow health' >&2
    exit 1
  fi
  sleep 2
done

"$engine" exec -i "$container" env TVIEW_ELASTICSEARCH_URL=http://127.0.0.1:9200 bash -s \
  < tests/fixtures/elasticsearch/fixture-setup.sh
bash scripts/rust-run.sh "$RUST_TOOLCHAIN" cargo test --locked --features elasticsearch \
  --test elasticsearch_live -- --ignored
