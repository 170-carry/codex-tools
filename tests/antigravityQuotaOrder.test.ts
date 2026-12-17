import assert from "node:assert/strict";
import test from "node:test";
import { geminiQuotaGroups } from "../src/utils/antigravityQuota.ts";

const group = (name: string, remainingPercent = 75) =>
  ({ name, windows: [{ label: "", remainingPercent, resetAt: null }] });

test("preview prefers newer general models and keeps the provider's quota values", () => {
  const groups = [
    group("Gemini 3.9 Flash"), group("Gemini 4 Image"), group("gemini-4-hydrogen"),
    group("Gemini 4 Neon", 0), group("Gemini 3.10 Flash"), group("Gemini 4 Flash Lite"),
  ];
  assert.deepEqual(geminiQuotaGroups(groups), [groups[3], groups[2], groups[5], groups[4], groups[0], groups[1]]);
});

test("older-only accounts retain real names and distinct balances", () => {
  const original = group("Gemini 3 Pro");
  const second = group("Gemini 3 Pro", 25);
  assert.deepEqual(geminiQuotaGroups([original, group("GPT"), second, group("gemini 3 pro")]), [original, second]);
});
