---
name: sync-maa-api
description: Track changes to MaaCore APIs, task parameters, callbacks, and runtime behavior, and update maa-cli accordingly. Use for baseline audits, periodic syncs, release checks, and reviews of specific upstream changes.
---

# Sync MAA API

Check both directions of the [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights) integration. What does maa-cli ask MaaCore to do, and what does maa-cli infer from its callbacks? A change in callback timing or meaning can affect execution even when every API signature and JSON field stays the same.

Compare the same v2 configuration across revisions. Check account selection, spending, retries, termination and user-visible output.

## Comparison range

Read the last audit, open findings and linked PRs in [maa-cli#740](https://github.com/MaaAssistantArknights/maa-cli/issues/740). Record the exact commits of both repositories. Use the requested upstream revision, the release tag for a release check, or the upstream development branch for a routine sync. Read source, resources and documentation at the same revision.

- For the first audit, map public APIs and registered tasks to their callers. Trace consumed callbacks back to their emitters and look for related messages the CLI misses. Version comments in parameter declarations identify sources only.
- For incremental checks, use `git log --oneline BASE..TARGET` and `git diff --stat BASE TARGET` when the baseline is an ancestor of the target. Include plugins, controllers and task resources that affect callback emission. Revisit open findings.
- Review new maa-cli fields, decoders and consumers even when MaaCore has not changed.
- Report a single PR, an older release or a divergent branch separately. Keep the main tracking baseline intact.

## Requests to MaaCore

Compare the upstream implementation with `docs/zh-cn/protocol/integration.md`. Follow each affected call from the v2 configuration to the values MaaCore actually reads.

- **C API and options.** Compare `include/AsstCaller.h` and its implementation with `maa-sys`, `maa-core` and Worker calls. Check return values, ownership, error handling and supported versions.
- **Devices and resources.** Trace connection, screenshot and touch changes through profile resolution, environment management and device reuse. Check how resource loading and differences between game servers affect installation and updates.
- **Tasks.** Follow task registration, `set_params`, later updates and runtime reads. Compare `maa-types` and `maa-task-params` with wire names, types, defaults, ranges, conditional requirements and fallback names. A documented `number` may require an integer.

Keep the full Rust parameters available to the Worker and other clients. Trace ordinary, `@no_input` and profile-injected fields through `params`, `inputs`, `overrides` and the final JSON. Check that unknown fields cannot bypass these restrictions.

When a previously unknown field becomes typed, compare `maa check`, evaluation and the final payload for a configuration that used to pass it through. Verify that unrelated unknown fields still pass through. Check how supported MaaCore versions handle renamed or deprecated fields. Follow affected presets and imports into v2, then compare the generated JSON Schema, examples and user documentation with what the CLI accepts.

## Callbacks from MaaCore

Match the IDs in `src/MaaCore/Common/AsstMsg.h` to `MessageKind` in `maa-types`. Compare the affected emitters with `docs/zh-cn/protocol/callback-schema.md`. Trace the old and new sequences.

1. **Emission.** Identify the trigger, message kind, task ID, discriminator and payload. Check when the message can repeat, arrive late or disappear on failure, cancellation or retry. Inspect the task resources when a step name determines the event.
2. **Decoding.** Follow `Callback::decode` in `maa-callback` and event routing in `maa-worker`. Check `what`, `subtask` and `details.task` as well as missing, zero or stale task IDs. Distinguish intentionally ignored messages, unknown variants and known events lost when a field changes name, type or optionality.
3. **State and decisions.** Follow the same `maa_callback::Event` through `RunEvent::Message` and `RunStatus::apply`. Check task details and totals against the decisions in `maa-executor` about login, reconnection, remaining limits and completion. A completion callback can follow a disconnect.
4. **Output.** Compare v2 progress, warnings and summaries with the resulting state. Distinguish the configured account from the name MaaCore reads on screen. Keep raw callbacks in the Worker and route report requests separately from events.

## Verification and fixes

Use a focused case that distinguishes the old and new behavior. A v2 `--dry-run` shows the plan only. For a callback change, replay a minimal sequence based on real messages or upstream source. Check the decoded events, their order and the resulting decision. Record which behavior you observed and which you inferred from source.

For example, replay a `Fight` with a medicine limit of three. `SubTaskStart` for `UseMedicine` only starts the step. After confirmation, `MedicineCounterTaskPlugin` emits `SubTaskExtraInfo` with `count` and `is_expiring`. If it reports two ordinary potions and the game goes offline, the summary should count two and the resumed task should allow one.

Link each finding to pinned source. Describe the trigger, behavior change and user impact. Distinguish upstream bugs, documentation errors and maa-cli fixes. Check existing PRs. For a review request, report findings without editing.

During a sync, update affected callers, decoders, event types, consumers and documentation together. Remove obsolete workarounds after checking supported versions. For parameter or configuration changes, review the schemas generated by `cargo x schema`, but do not commit them. Bring policy decisions about defaults, account selection or spending limits to maintainers with a concrete scenario and recommendation.

## Tracking

Publish PRs or update #740 only when authorized. Use `Refs #740` in PRs and leave merging to maintainers. Otherwise provide the local changes and a proposed tracking update.

Advance the baseline only after checking both requests and callbacks. Reread #740 before writing and preserve other contributors' updates. Record both commits, unresolved differences and linked PRs. Track audit completion separately from merged fixes. If source was unavailable, coverage was partial or someone else advanced the baseline, leave it unchanged and explain the gap. Skip routine comments when only the progress record needs updating.
