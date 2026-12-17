import type { AntigravityAccount } from "../components/antigravity/types";

type QuotaGroup = NonNullable<AntigravityAccount["quota"]>["groups"][number];

function modelRank(group: QuotaGroup, label: string) {
  const name = label.replaceAll("_", " ");
  const [, major = "0", minor = "0"] = /gemini[\s_-]*(\d+)(?:\.(\d+))?/.exec(name) ?? [];
  const specialized = /\b(image|imagen|audio|tts|video|embedding|veo|lyria|robotics)\b/.test(name);
  const tier = /\b(neon|pro|ultra)\b/.test(name) ? 4 : /\bhydrogen\b/.test(name) ? 3
    : /\b(lite|mini)\b/.test(name) ? 1 : /\bflash\b/.test(name) ? 2 : 0;
  return { group, name, specialized: Number(specialized), major: Number(major), minor: Number(minor), tier };
}

export function geminiQuotaGroups(groups: QuotaGroup[]): QuotaGroup[] {
  const seen = new Set<string>();
  const ranked = [];
  for (const group of groups) {
    const name = group.name.toLowerCase();
    if (!name.includes("gemini")) continue;
    const key = `${name}:${JSON.stringify(group.windows)}`;
    if (seen.has(key)) continue;
    seen.add(key);
    ranked.push(modelRank(group, name));
  }
  return ranked.sort((a, b) =>
    a.specialized - b.specialized || b.major - a.major || b.minor - a.minor ||
    b.tier - a.tier || a.name.localeCompare(b.name)
  ).map(entry => entry.group);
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
