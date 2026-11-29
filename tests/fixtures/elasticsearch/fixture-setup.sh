#!/usr/bin/env bash
set -eu

endpoint=${TVIEW_ELASTICSEARCH_URL:?Run bash scripts/preflight.sh elasticsearch}
if [[ ! "$endpoint" =~ ^http://127\.0\.0\.1:[0-9]+$ ]]; then
  echo 'Fixture setup requires the disposable loopback endpoint' >&2
  exit 1
fi

fixture_curl() { curl --noproxy '*' --max-time 30 -fsS "$@"; }

fixture_curl -X PUT "$endpoint/logs-a" \
  -H 'content-type: application/json' \
  -d '{"mappings":{"properties":{"@timestamp":{"type":"date"},"log.level":{"type":"keyword"},"message":{"type":"text","fields":{"keyword":{"type":"keyword"}}},"tags":{"type":"keyword"},"latency":{"type":"long"},"runtime_source":{"type":"keyword"}},"runtime":{"day":{"type":"keyword","script":{"source":"emit(\"fixture\")"}}}}}'

printf '{"create":{"_index":"logs-a","_id":"one"}}\n{"@timestamp":"2026-01-01T00:00:00Z","log.level":"error","message":"boom","tags":["prod","api"],"latency":42,"runtime_source":"a"}\n{"create":{"_index":"logs-a","_id":"two"}}\n{"@timestamp":"2026-01-02T00:00:00Z","log.level":"info","message":"ok","tags":["prod"],"latency":7,"runtime_source":"b"}\n' |
  fixture_curl -X POST "$endpoint/_bulk?refresh=true" \
    -H 'content-type: application/x-ndjson' --data-binary @-
fixture_curl -X POST "$endpoint/logs-a/_alias/logs-current"

fixture_curl -X PUT "$endpoint/logs-conflict_a" \
  -H 'content-type: application/json' \
  -d '{"mappings":{"properties":{"conflicted":{"type":"long"}}}}'
fixture_curl -X PUT "$endpoint/logs-conflict_b" \
  -H 'content-type: application/json' \
  -d '{"mappings":{"properties":{"conflicted":{"type":"keyword"}}}}'
fixture_curl -X PUT "$endpoint/.hidden-fixture" \
  -H 'content-type: application/json' \
  -d '{"settings":{"index.hidden":true}}'
fixture_curl -X PUT "$endpoint/logs-unavailable?wait_for_active_shards=0" \
  -H 'content-type: application/json' \
  -d '{"settings":{"index.routing.allocation.include._name":"no-such-node"},"mappings":{"properties":{"message":{"type":"keyword"}}}}'

fixture_curl -X PUT "$endpoint/_index_template/tview-events" \
  -H 'content-type: application/json' \
  -d '{"index_patterns":["events-*"],"data_stream":{},"template":{"mappings":{"properties":{"@timestamp":{"type":"date"},"message":{"type":"keyword"}}}}}'
fixture_curl -X POST "$endpoint/events-fixture/_doc?op_type=create&refresh=true" \
  -H 'content-type: application/json' \
  -d '{"@timestamp":"2026-01-03T00:00:00Z","message":"stream"}'
