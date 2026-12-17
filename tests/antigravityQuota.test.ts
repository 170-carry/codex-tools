import test from "node:test";
import assert from "node:assert/strict";
import { geminiQuotaGroups } from "../src/utils/antigravityQuota.ts";

test("geminiQuotaGroups prioritizes newest popular models and demotes specialized image models", () => {
  const groups = [
    "Gemini 3 Flash",
    "Gemini 3.1 Flash Image",
    "Gemini 3.1 Flash Lite",
    "Gemini 3.5 Flash Lite",
    "gemini-3.8-flash-tiered",
    "gemini-4-hydrogen-sonar",
  ].map((name) => ({
    name,
    windows: [{ label: "", remainingPercent: 94, resetAt: 1893456000 }],
  }));

  const ordered = geminiQuotaGroups(groups).map((g) => g.name);
  assert.deepEqual(ordered, [
    "gemini-4-hydrogen-sonar",
    "gemini-3.8-flash-tiered",
    "Gemini 3.5 Flash Lite",
    "Gemini 3.1 Flash Lite",
    "Gemini 3 Flash",
    "Gemini 3.1 Flash Image",
  ]);
});

test("geminiQuotaGroups prioritizes flagship tiers within the same version", () => {
  const groups = [
    "Gemini 4 Flash Lite",
    "Gemini 4 Flash",
    "Gemini 4 Hydrogen",
    "Gemini 4 Pro",
    "Gemini 4 Neon",
  ].map((name) => ({
    name,
    windows: [{ label: "", remainingPercent: 90, resetAt: 1893456000 }],
  }));

  const ordered = geminiQuotaGroups(groups).map((g) => g.name);
  assert.deepEqual(ordered, [
    "Gemini 4 Neon",
    "Gemini 4 Pro",
    "Gemini 4 Hydrogen",
    "Gemini 4 Flash",
    "Gemini 4 Flash Lite",
  ]);
});
