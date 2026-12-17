import type { CodexAccountTokenUsage } from "../../types/app";

export type AntigravityAccount = {
  id: string;
  label: string;
  email: string;
  isCurrent: boolean;
  expiresAt: number;
  quota?: {
    updatedAt: number;
    groups: { name: string; windows: { label: string; remainingPercent: number | null; resetAt: number | null }[] }[];
  } | null;
  quotaError?: string | null;
  nativeAuth?: {
    kind: "ready" | "locationRestricted" | "blocked" | "needsLogin" | "unverified";
    message: string | null;
    checkedAt: number;
  } | null;
};

export type AntigravityAccounts = { accounts: AntigravityAccount[] };
export type AntigravityLogin = { sessionId: string; url: string };
export type AntigravityAccountTokenUsage = CodexAccountTokenUsage;
export type AntigravityTokenUsageSnapshot = {
  updatedAt: number;
  accounts: AntigravityAccountTokenUsage[];
};
