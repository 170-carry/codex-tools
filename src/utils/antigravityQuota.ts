import type { AntigravityAccount } from "../components/antigravity/types";

type QuotaGroup = NonNullable<AntigravityAccount["quota"]>["groups"][number];

const SPECIALIZED_TOKENS = new Set([
  "image",
  "imagen",
  "audio",
  "tts",
  "video",
  "embedding",
  "veo",
  "lyria",
  "robotics",
]);

function parseGeminiVersion(lower: string): [number, number] {
  const match = lower.match(/gemini[\s_-]*(\d+)(?:\.(\d+))?/);
  if (!match) return [0, 0];
  return [Number(match[1]) || 0, Number(match[2]) || 0];
}

function modelTier(tokens: Set<string>): number {
  if (tokens.has("neon") || tokens.has("pro") || tokens.has("ultra")) return 5;
  if (tokens.has("hydrogen")) return 4;
  if (tokens.has("lite") || tokens.has("mini")) return 2;
  if (tokens.has("flash")) return 3;
  return 1;
}

function compareGeminiModelNames(a: string, b: string): number {
  const lowerA = a.toLowerCase();
  const lowerB = b.toLowerCase();
  const tokensA = new Set(lowerA.split(/[^a-z0-9]+/).filter(Boolean));
  const tokensB = new Set(lowerB.split(/[^a-z0-9]+/).filter(Boolean));
  const specA = [...tokensA].some(t => SPECIALIZED_TOKENS.has(t)) ? 1 : 0;
  const specB = [...tokensB].some(t => SPECIALIZED_TOKENS.has(t)) ? 1 : 0;
  if (specA !== specB) return specA - specB;
  const [majA, minA] = parseGeminiVersion(lowerA);
  const [majB, minB] = parseGeminiVersion(lowerB);
  if (majA !== majB) return majB - majA;
  if (minA !== minB) return minB - minA;
  const tierDiff = modelTier(tokensB) - modelTier(tokensA);
  if (tierDiff !== 0) return tierDiff;
  return lowerA.localeCompare(lowerB);
}

export function geminiQuotaGroups(groups: QuotaGroup[]): QuotaGroup[] {
  const seen = new Set<string>();
  return groups
    .filter(group => {
      const key = `${group.name.toLowerCase()}:${JSON.stringify(group.windows)}`;
      if (!group.name.toLowerCase().includes("gemini") || seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .sort((a, b) => compareGeminiModelNames(a.name, b.name));
}

export function verifiedCurrentAccount(account: AntigravityAccount): boolean {
  return account.isCurrent && account.nativeAuth?.kind === "ready";
}

export function nativeAuthLabel(kind: NonNullable<AntigravityAccount["nativeAuth"]>["kind"]) {
  switch (kind) {
    case "locationRestricted": return "Location unavailable";
    case "blocked": return "Account unavailable";
    case "needsLogin": return "Login required";
    default: return "Login unverified";
  }
}
