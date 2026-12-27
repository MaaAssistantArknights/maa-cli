---
name: sync-maa-api
description: Track upstream MaaCore API and behavioral changes and update maa-cli accordingly. Use for baseline audits, periodic syncs, release checks, or reviews of specific upstream changes.
---

# Sync MAA API

Compare the same v2 configuration before and after a [MaaCore](https://github.com/MaaAssistantArknights/MaaAssistantArknights) change. Can the task still run? Which account does it use, what does it spend, when does it stop, and what does the user see? Check these outcomes even when API signatures stay the same.

## Comparison range

Read the last complete check, open findings and linked PRs in [maa-cli#740](https://github.com/MaaAssistantArknights/maa-cli/issues/740). Record the exact commits of both repositories. Use the requested upstream revision, the release tag for a release check, or the upstream development branch for a routine sync. Read source, resources and documentation at the same revision.

- For the first audit, compare registered tasks and public APIs with their actual callers in maa-cli. A version in a parameter declaration identifies only the source of that field.
- If the last checked commit is an ancestor of the target, use `git log --oneline BASE..TARGET` and `git diff --stat BASE TARGET` upstream to locate changes. Read the affected implementations and revisit open findings.
- Check new or changed maa-cli callers since the previous audit. A newly typed field or event consumer can expose an existing mismatch even when MaaCore has not changed.
- Report a single PR, an older release or a divergent branch separately. Keep the main tracking baseline intact.

## From upstream changes to user impact

Compare `docs/zh-cn/protocol/integration.md` and `docs/zh-cn/protocol/callback-schema.md` with the upstream implementation. Link to the relevant source at the checked commit. Distinguish upstream bugs, documentation errors and changes that require a maa-cli fix.

| Area | Upstream evidence | Follow in maa-cli |
| --- | --- | --- |
| C API and instance options | `include/AsstCaller.h`, implementation, return values and ownership | `maa-sys` bindings, `maa-core` wrappers, Worker calls, errors and version requirements |
| Tasks | Registration, `set_params`, parameter updates and runtime reads | Task types, v2 configuration, presets and JSON sent to MaaCore |
| Callbacks | Emission sites, conditions, order, task IDs and payloads | Worker decoding, shared events and state, execution decisions and v2 output |
| Devices and resources | Connection, screenshots, touch, resource loading and server differences | Profile resolution, environment management, device reuse, installation and resource updates |

### Task parameters

Check `maa-types` and the declarations in `maa-task-params` against the actual wire names, types, defaults, ranges, conditional requirements and fallback names. For example, a documented `number` may require an integer. Keep the full Rust parameters available to the Worker and other clients.

- Trace ordinary fields, `@no_input` fields and profile-injected fields through `params`, `inputs`, `overrides` and the final payload. Check that unknown fields cannot bypass these restrictions.
- When a previously unknown field becomes typed, compare `maa check`, evaluation and the final JSON for a configuration that used to pass it through. Verify that unrelated unknown fields still pass through. Check how supported MaaCore versions handle renamed or deprecated fields.
- Follow affected presets and imports into v2. Compare the generated JSON Schema, examples and user documentation with what the CLI accepts.

### Callbacks and execution

Trace a real or source-backed sequence through the affected consumers. Distinguish starting an operation, confirming it, failing it and retrying it.

1. Check task attribution and filtering in `maa-worker`, including missing, zero and stale task IDs. Look for decoders that silently drop a whole event when a field changes type or becomes optional. Keep raw callbacks in the Worker, mask accounts and route report requests separately from public events.
2. Follow the decoded `CoreEvent` through `maa-run-types`. Check how `RunStatus::apply` updates task details and totals, especially across retries.
3. Check how `maa-executor` uses the result for login, reconnection, remaining limits and task completion. Compare the affected progress messages, warnings and summaries in the v2 CLI.

For example, `SubTaskStart` for `UseMedicine` only starts the step. The subsequent `SubTaskExtraInfo` confirms consumption. Check how the decoder handles `count` and `is_expiring`. After a disconnect, the confirmed quantity must appear once in the summary and reduce the remaining allowance exactly once.

## Findings and fixes

For each difference, describe the trigger, previous and new behavior, and user impact. Check for existing fixes and open PRs. For a review request, report findings without editing.

During a sync, prepare clear fixes and remove workarounds whose original cases now work across supported versions. Update affected examples and documentation. For configuration or parameter changes, regenerate and review the schemas with `cargo x schema`. Leave policy choices such as changing defaults, account selection or spending limits to maintainers, with a concrete scenario and recommendation.

Use a focused test that distinguishes the two behaviors. A v2 `--dry-run` shows the plan only. Separate results observed during execution from conclusions based on source, and state what remains unverified.

## Tracking

Publish PRs or update #740 only when authorized. Use `Refs #740` in PRs and leave merging to maintainers. Otherwise provide the local changes and a proposed tracking update.

After a complete check, reread #740 before writing. Preserve other contributors' updates and open findings. Record both checked commits, unresolved differences and linked PRs in the progress section. Track audit completion separately from merged fixes. If source was unavailable, the check was partial or someone else advanced the baseline, leave the baseline unchanged and explain the gap. Skip routine comments when only the progress record needs updating.
