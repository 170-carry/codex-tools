import type { AntigravityAccount } from "../components/antigravity/types";

type QuotaGroup = NonNullable<AntigravityAccount["quota"]>["groups"][number];

export function geminiQuotaGroups(groups: QuotaGroup[]): QuotaGroup[] {
  const seen = new Set<string>();
  return groups.filter(group => {
    const key = `${group.name.toLowerCase()}:${JSON.stringify(group.windows)}`;
    if (!group.name.toLowerCase().includes("gemini") || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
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
