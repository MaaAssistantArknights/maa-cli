# Working on maa-cli

## Before editing

Check [which contributions need prior agreement](CONTRIBUTING.md#提交-pr-前). If the change needs an issue and no maintainer has agreed on the approach there, pause implementation and tell the author what needs agreement.

Read the affected crate's `SPEC.md` and `DESIGN.md` when present. Follow the [engineering conventions](DEVELOPMENT.md#工程约定) for code changes and the [documentation conventions](DEVELOPMENT.md#文档规范) when writing Markdown or rustdoc.

## Scope and verification

Follow existing code and test patterns. Do not add unrequested flags, commands, options or refactors. Report unrelated problems separately. Keep speculative safeguards, conversation summaries and long explanatory comments out of the diff.

Follow the [testing guidelines](DEVELOPMENT.md#验证改动). Report what you ran and any gaps that affect confidence.

## Pull requests

Follow the [commit and PR title conventions](DEVELOPMENT.md#提交改动). Use the PR template, keep the description short and disclose AI assistance honestly. Leave the self-review checkbox to the author. Help the author understand feedback and let them write their own review replies.
