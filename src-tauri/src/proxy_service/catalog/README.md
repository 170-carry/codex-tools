# Codex model metadata

`codex-models.json` is derived from OpenAI Codex's Apache-2.0 licensed
[`codex-rs/models-manager/models.json`](https://github.com/openai/codex/blob/main/codex-rs/models-manager/models.json),
Git blob `77e0389c56000ca19df5029278c30c3e9528af51`, retrieved on 2026-10-05.
The upstream license is included in `LICENSE`.

Modifications: retain only text models supported by this proxy. At runtime,
mirror each model's `model_messages.instructions_template` into the legacy
`base_instructions` field for older clients, avoiding duplicate embedded data. Keep instructions and capability
metadata together; inventing a minimal picker entry also changes the agent's
tools, prompt, reasoning options, and context window.

API-key Codex clients with an overridden OpenAI base URL can ignore both
`/v1/models` and their ChatGPT model cache. The explicit `model_catalog_json`
setting makes discovery independent of that cache and works offline. The
binding code filters this seed by the proxy's model switches and the bound
key's whitelist. Image-only API models are intentionally absent.

When adding a supported Codex model, update this metadata from upstream too,
retain its license, and run `scripts/check-codex-model-discovery.py` against the
desktop-bundled Codex binary. This catalog describes proxy compatibility, not
the upstream account's model entitlements.

GPT-6.1 Terra metadata was added from the same upstream path, Git blob
`489ebe3f2483348641a16160ce8491dd077eabca`, retrieved on 2026-11-07.
Existing models retain their previously verified metadata.

GPT-6.2 Sol and Astra are bundled from upstream blob
`56e0f43cb66259e3b8d5a59d8ff12f41e1c8be06`. The proxy refreshes the public
OpenAI Codex catalog at startup and hourly, retaining the last successful copy offline.

GPT-6.3 Astra uses the metadata from Codex `rust-v0.177.4`, upstream blob
`4a770ec93bc3850a64b7335cd47bcae47e129a5e`.

At startup and hourly, the proxy checks the stable `@openai/codex` version
on npm alongside the model catalog. The two caches update independently.
New requests use the latest stable version seen or the bundled version,
whichever is newer. This updates proxy headers only.
