# Runbook: LLM provider outage

Alert: `first_token_p95` or `answer_p95` burn, or `error_rate` burn caused by
LLM calls. Panel: **Analytics → Operations → LLM cost & tokens** (failed
calls) and **SLO burn**.

## Trigger

- The provider returns 5xx, times out, or rejects the key.
- First-token latency crosses the threshold long enough to burn the budget.
- A quota is exhausted and calls start failing.

## Impact

Chat answers stall or fail. Tool calls that do not need the model keep working,
and so do channels that use scripted replies, so the product degrades instead
of stopping. Users must see an explanation and a retry action — never a blank
answer.

## Diagnosis

```bash
# 1. What is failing, and with which error?
psql -h localhost -U postgres -d botserver -c \
  "SELECT model, COUNT(*) AS failures, MAX(error) AS last_error
     FROM llm_metrics
    WHERE NOT success AND timestamp > NOW() - INTERVAL '30 minutes'
    GROUP BY model ORDER BY failures DESC;"

# 2. Is it latency or errors? p95 of both signals in the last hour.
psql -h localhost -U postgres -d botserver -c \
  "SELECT percentile_cont(0.95) WITHIN GROUP (ORDER BY ttft_ms)    AS ttft_p95,
          percentile_cont(0.95) WITHIN GROUP (ORDER BY latency_ms) AS answer_p95,
          COUNT(*) FILTER (WHERE NOT success) AS failures,
          COUNT(*) AS calls
     FROM llm_metrics WHERE timestamp > NOW() - INTERVAL '1 hour';"

# 3. Is the provider reachable at all?
curl -s -o /dev/null -w '%{http_code}\n' <llm-url>

# 4. Is the local model server up (self-hosted deployments)?
sudo incus exec llm -- pgrep -a llama-server || sudo incus exec llm -- systemctl status llm
```

## Local engine: readiness, not the port

A `llama-server` binds its port before it has loaded the weights, and it queues
a completion instead of refusing one. A chat turn therefore cannot use "the port
answers" as its contract: the guard in front of a local generation asks the
engine's own `/health` and `/props` (`botllm::local::readiness`) and refuses the
turn with the code `local_engine_not_ready` when the engine cannot serve. The
refusal carries `state` and `retry_after_ms` in `error_params`, so the person
sees a sentence instead of a stalled answer.

States and what they mean:

| `state` | Meaning | Action |
|---|---|---|
| `loading` | The process is up, the weights are still being mapped | Wait; the refusal says when to retry |
| `unreachable` | The engine answered 5xx or nothing is listening | Start the engine |
| `model_mismatch` | `/props` names a different model file than Settings → Model | Activate the intended model |
| `context_too_small` | One slot sees under 2 048 tokens | Raise the context size |
| `slots_short` | The engine opened fewer slots than the admission gate admits | Restart the engine or lower the slot count |

```bash
# What the engine says about itself (loopback engine from Settings → Model).
curl -s http://127.0.0.1:8081/health
curl -s http://127.0.0.1:8081/props | head -c 400

# What the replica reports, including the verdict and the admitted capacity.
curl -s http://localhost:8080/api/ready | python3 -m json.tool | grep -A9 '"llm"'
```

`/api/ready` carries the verdict in `dependencies.llm.detail` (`state`, `model`,
`per_slot_ctx`, `slots`) and marks the replica `degraded` — not `unavailable` —
while the local engine cannot answer, because every route that does not need the
model keeps working.

## Per-replica signals

`GET /metrics` (Prometheus text format) answers with the series below. Every one
of them carries `replica="<host>-<pid>"`, so a sick node can be told from a
healthy one without reading its logs.

| Series | Meaning |
|---|---|
| `gb_replica_http_requests_per_minute` | Requests this replica served in the last minute |
| `gb_replica_http_error_ratio` | Share of those that answered 5xx |
| `gb_llm_queue_depth{class}` | Callers waiting for a local engine slot |
| `gb_llm_slots_active{class}` · `gb_llm_slots_total` | Admitted capacity and what is in use |
| `gb_llm_queue_wait_ms{class,stat}` | Time a caller spent waiting for a slot (`stat` is `avg` or `max`) |
| `gb_llm_ttft_ms{class,stat}` | Admission to the first content delta (`stat` is `avg` or `max`) |
| `gb_llm_decode_bytes_per_second{class}` | Pace of the answer once it starts |
| `gb_llm_generation_ms{class,stat}` | How long one generation held its slot (`stat` is `avg` or `max`) |
| `gb_llm_refused_queue_full` · `gb_llm_refused_wait_timeout` | Refusals by reason |
| `gb_llm_engine_ready` · `gb_llm_engine_state{state}` | The last engine verdict |
| `gb_llm_engine_ctx_per_slot` · `gb_llm_engine_slots` | What the engine reports it opened |
| `gb_job_lease{model}` | `1` while this replica owns the model download |

A model download is single-writer across replicas: the claim file
`{file}.lock` in the models directory names the owner, is refreshed while bytes
arrive, and is taken over only when it has not been refreshed for 90 s
(`botsettings::on_device_ai::download_lease`). A second replica answers the start
request with `409 download_owned_elsewhere` instead of writing the same `.part`
file.

## Mitigation

1. **Switch provider or model.** Model routing supports a fallback chain; the
   configured chain is documented in [Model Routing](https://github.com/generalbots/botbook/blob/main/src/13-ai-os/model-routing.md).
   Point the bot (or the global fallback in `secret/gbo/llm`) at a healthy
   model, then restart the process so the provider is rebuilt.

```bash
vault kv put secret/gbo/llm url=<healthy-chat-completions-url> model=<healthy-model> openai_key=<key>
sudo incus exec bot -- systemctl restart botserver
```

2. **Stop the burn while the provider is down.** A degraded answer is better
   than a hung request: reduce the per-request timeout and let the fallback
   message run. The user-facing text must name the outage and offer a retry.

3. **Protect the budget.** If a single bot or tenant is consuming the quota,
   drain it with [drain or disable a tenant](./runbook-disable-tenant.md)
   before rotating providers, so the fallback capacity serves everyone else.

4. **Never mock in production.** A mock provider is for staging drills only;
   in production, degrade with an explicit message and keep the real error in
   `llm_metrics` so the postmortem has evidence.

## Verification

```bash
# Failed calls must stop accumulating.
psql -h localhost -U postgres -d botserver -c \
  "SELECT COUNT(*) FROM llm_metrics
    WHERE NOT success AND timestamp > NOW() - INTERVAL '5 minutes';"

# And first-token latency must return under the threshold.
psql -h localhost -U postgres -d botserver -c \
  "SELECT percentile_cont(0.95) WITHIN GROUP (ORDER BY ttft_ms)
     FROM llm_metrics WHERE timestamp > NOW() - INTERVAL '10 minutes';"
```

Expected: no new failures, `ttft_p95` under the 2 s threshold in
`ops/slo.yaml`, and the SLO panel back to `within budget` within one burn
window. Then run one real chat turn in the browser: the answer must stream
normally, not fall back.

## Rollback

Restore the previous provider entry (Vault keeps versions) and restart. If the
fallback is what is failing, remove it so traffic returns to the primary.

## Escalation

Owner: `ai-oncall`. Escalate to `platform-oncall` when the outage also affects
the local model server or the vector database, and to the incident commander
when the outage lasts more than 30 minutes (SEV1 by duration).
