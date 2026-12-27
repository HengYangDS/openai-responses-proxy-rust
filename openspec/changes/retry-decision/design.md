# Design

## Context

`http_error` handles an HTTP failure after reading the error body, classifying it and recording rate limits. It then walks a fixed ladder of `if` statements: provider-bound degradation (when the classification says so and input-variant recovery has not run), the used-capacity terminal, capacity recovery, input-variant exhaustion, exact validation recovery, response-failed recovery then exhaustion, transient backoff retries, and the terminal relay. `transport_error` walks: outcome-unknown terminal, capacity or input-variant transport terminal, transient backoff retries, and transport exhaustion. A declined provider-bound, input-variant or response-failed recovery lets the ladder continue; a declined capacity recovery is terminal. Every branch interleaves logging, telemetry, pauses, payload sends and exchange mutations, so none of it can be driven by a test.

## Goals / Non-Goals

**Goals:**

- One pure function decides the next action from the current decision state and the attempt outcome.
- Tests drive both ladders and their boundaries without a transport, settings, the clock or logging.
- Executors keep the existing side effects, order, strings, telemetry and wire payloads unchanged.

**Non-Goals:**

- Changing which recovery runs, the retry ceiling, backoff values, payloads, log lines or HTTP statuses.
- Moving the settings reads, body projections or recovery mutations into the decision.
- Changing the attempt loop in `open_upstream`.

## Decisions

**Pure decision module `exchange_decision.rs`.** `DecisionState` holds the counters and flags the ladder reads: `attempt`, `response_failed_stages`, `used_capacity_recovery`, `used_input_variant_dialogue`, and `declined` (a `Declined` struct with `provider_bound`, `input_variant` and `response_failed` set when that recovery attempt declined during this error). `AttemptOutcome` is `Http { status_code, disposition, exact, provider_bound }` or `Transport { outcome_unknown }`. `Disposition` is `None`, `Capacity`, `Full` or `Other`, parsed from the protocol's disposition string at the boundary so any unknown non-empty code keeps the old retryable treatment. `Action` names the next step: `ProviderBound`, `Capacity`, `CapacityRejected`, `InputVariantExhausted`, `InputVariant`, `ResponseFailed`, `ResponseFailedExhausted`, `Retry { backoff_index }`, `HttpTerminal`, `OutcomeUnknown`, `RecoveryTransportError` and `TransportExhausted`.

**The ladder moves into `decide`.** The if-chains of `http_error` and `transport_error` become one match on the outcome with the same conditions and the same order. `transient_retries_used` is `attempt - response_failed_stages`; the retry ceiling stays `MAX_ATTEMPTS - 1`; a retry action carries the backoff index. `DecisionState::of(exchange, attempt)` is the single boundary that reads the state from `Exchange`.

**Recovery decline re-enters `decide`.** The existing recovery functions both decide and mutate, so `decide` names a recovery attempt and the executor calls it. When `recover_provider_bound_degradation`, `recover_input_variant` or `recover_response_failed` returns false, the executor marks the decline and calls `decide` again; the ladder falls through exactly as the old `if` chain did. A declined capacity recovery stays terminal and does not re-enter.

**Executors keep their side effects.** `http_error` and `transport_error` build the state and outcome at the boundary, then loop over `decide` and run the former branch bodies (logs, telemetry, cooldowns, pauses, payload sends, recovery mutations) unchanged. Outcome kinds that cannot reach an executor's match arm are marked unreachable, and the decision tests pin which outcome yields which actions.

**Survey.** `tool-survey` ran before `exchange_decision.rs` was created; no installed skill or tool provides an in-repo pure decision for this relay, so the module is a small repository-local function implementing the review's recommendation.

## Risks / Trade-offs

- The decision and the executor must stay in step: a missing decline mark would change the ladder. Unit tests pin the order and fall-throughs, and the existing tests plus the full Proof cover wire behaviour.
- The module adds a source file and a unit-test module while removing the interleaved conditions from `exchange_retry.rs`.
