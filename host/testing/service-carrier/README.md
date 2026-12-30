# Service carrier qualification

Run from Graphshell's root on Windows or Linux:

```sh
cargo test --manifest-path host/Cargo.toml -p service-carrier-qualification --features wrpc --test admission -- --nocapture --test-threads=1
cargo test -p graphshell-endpoint --features wit-ipc,wit-testkit,relay --lib --test dispatch --test transport --test relay_over_wit --test wit_carrier --test wit_verbs --test streaming -- --nocapture
```

The first command opens a fresh named pipe or Unix socket per binding.
Both ends live in the test process. Djinn checks the connected peer and
a route grant for this test app. Windows checks its image; Linux uses a
disposable launch handle issued by the test. Reject an ungranted app,
then a wrong channel. Complete the challenge and Ostiary's channel opening
on the successful attempt. This never contacts an installed resident.

After `ChannelOpened`, compare the **same generated calls** in two modes:

- **Plain:** request, response, repeat. A pending response holds up the
  next call. There is no extra length wrapper around wRPC.
- **Yamux:** open a stream per invocation. Drive the connection while calls
  wait. There are eight call slots and eight initial windows of receive
  credit in this fixture. wRPC paths *within* a call carry the body's
  stream and completion. A reset ends its own invocation. A disconnect
  ends the binding, including idle sessions.

`tests/admission.rs` checks both transcripts and provider state, waits,
release, retry after an unread acknowledgement, grant lapse and stale
handles. Byte totals include both directions from handoff through shutdown;
elapsed time runs to the last result. They exclude admission. The extra
Yamux bytes buy progress for a sibling, not faster individual calls.

`tests/large.rs` shares the endpoint's test WIT and sealed Chirograph
keyframe. Require completion and verification before returning it. Fill a
Yamux window, observe a pending write, complete a settings read, then drain
or cancel. The second command includes the controlled small-buffer test
and an intentionally eager encoder. Revisit the latter on any upstream
change: the RC can combine a whole ready stream into one value.

This is the [stack plan's P5/P6 comparison](../../../design_docs/graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#p5-compare-the-wires-at-the-same-operation).
The routes, grant expiry, operators, multiplexing and large-result contract
are test fixtures. The public WIT, Chirograph wire and production resident
are unchanged. Transport credit and measured producer progress are not
limits on decoder allocations or total retained memory.
