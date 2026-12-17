import type { AntigravityAccounts } from "../../src/components/antigravity/types";

export function createAntigravityMockBackend() {
  const scenario = new URLSearchParams(location.search).get("antigravity");
  const auth = () => ({ kind: scenario === "restricted" ? "locationRestricted" as const : "ready" as const, message: null, checkedAt: Math.floor(Date.now() / 1000) });
  const data: AntigravityAccounts = { accounts: [
    { id: "ag-personal", label: "Personal", email: "personal@example.com", isCurrent: true, expiresAt: 1893456000 },
    { id: "ag-work", label: "Work", email: "work@example.com", isCurrent: false, expiresAt: 1893456000 },
  ] };
  const quota = (remaining: number) => ({ updatedAt: Math.floor(Date.now() / 1000), groups: [
    { name: "Gemini Models", windows: [{ label: "5h", remainingPercent: remaining, resetAt: Math.floor(Date.now() / 1000) + 7200 }, { label: "weekly", remainingPercent: 46, resetAt: Math.floor(Date.now() / 1000) + 86400 }] },
    { name: "Claude / GPT", windows: [{ label: "5h", remainingPercent: 63, resetAt: Math.floor(Date.now() / 1000) + 10800 }, { label: "weekly", remainingPercent: 18, resetAt: Math.floor(Date.now() / 1000) + 172800 }] },
  ] });
  const modelQuota = () => ({ updatedAt: Math.floor(Date.now() / 1000), groups: ["Gemini 3.5 Flash Lite", "Gemini 3.5 Flash Lite", "Gemini 3 Flash", "Gemini 3.1 Flash Image", "Gemini 3.1 Flash Lite", "Gemini 4 Pro"].map(name => ({ name, windows: [{ label: "", remainingPercent: 100, resetAt: 1893456000 }] })) });
  const applyQuota = () => data.accounts.forEach((account, index) => {
    account.quota = scenario === "models" ? modelQuota() : quota(index ? 0 : 72);
    if (scenario === "restricted") account.nativeAuth = auth();
    if (scenario === "issues") {
      account.quota = null;
      if (index) account.quotaError = "Antigravity 额度查询失败（HTTP 403）";
      else account.nativeAuth = { kind: "locationRestricted", message: "当前账号所在地区无法使用 Antigravity", checkedAt: Math.floor(Date.now() / 1000) };
    }
  });
  data.accounts[0].nativeAuth = auth();
  applyQuota();
  let warmupMinute: number | null = 9 * 60;
  let serial = 0;
  const pending = new Map<string, { resolve: (value: AntigravityAccounts) => void; reject: (reason: Error) => void }>();
  Object.assign(window, {
    __completeAntigravityOAuth: () => {
      for (const request of pending.values()) {
        data.accounts.push({ id: `ag-authorized-${serial}`, label: "Authorized", email: "authorized@example.com", isCurrent: false, expiresAt: 1893456000 });
        request.resolve(structuredClone(data));
      }
      pending.clear();
    },
  });
  return (command: string, payload?: Record<string, unknown>): unknown => {
    if (command === "antigravity_set_warmup") warmupMinute = payload?.minute as number | null;
    if (command === "antigravity_get_warmup" || command === "antigravity_set_warmup") {
      return { minute: warmupMinute, lastAttempt: null, completed: null };
    }
    if (command === "antigravity_get_token_usage") {
      return {
        updatedAt: Math.floor(Date.now() / 1000),
        accounts: [
          {
            accountId: "ag-personal",
            last24h: { inputTokens: 1200000, cachedInputTokens: 900000, outputTokens: 48000, reasoningOutputTokens: 0, totalTokens: 1248000 },
            last7d: { inputTokens: 4800000, cachedInputTokens: 3200000, outputTokens: 192000, reasoningOutputTokens: 0, totalTokens: 4992000 },
            last30d: { inputTokens: 9600000, cachedInputTokens: 6400000, outputTokens: 384000, reasoningOutputTokens: 0, totalTokens: 9984000 },
            lastActiveAt: Math.floor(Date.now() / 1000) - 180,
            responseCount24h: 42,
            outputTps24h: 86.4,
            outputTps7d: 82.1,
            latestOutputTps: 94.2,
          },
        ],
      };
    }
    if (command === "antigravity_prepare_oauth") return { sessionId: `session-${++serial}`, url: "https://accounts.google.com/o/oauth2/v2/auth?state=preview" };
    if (command === "antigravity_complete_oauth") return new Promise<AntigravityAccounts>((resolve, reject) => pending.set(String(payload?.sessionId), { resolve, reject }));
    if (command === "antigravity_cancel_oauth") {
      pending.get(String(payload?.sessionId))?.reject(new Error("Antigravity 授权已取消"));
      pending.delete(String(payload?.sessionId));
      return null;
    }
    if (command === "antigravity_import_accounts") {
      data.accounts.push({ id: `ag-file-${++serial}`, label: String(payload?.label || "Imported JSON"), email: `imported-${serial}@example.com`, isCurrent: false, expiresAt: 1893456000 });
      return structuredClone(data);
    }
    if (command === "antigravity_export_accounts") return "/tmp/antigravity-accounts.json";
    if (command === "antigravity_import_current") {
      data.accounts.push({ id: "ag-imported", label: String(payload?.label || "Imported"), email: "imported@example.com", isCurrent: true, expiresAt: 1893456000 });
      data.accounts.forEach(a => { a.isCurrent = a.id === "ag-imported"; });
      data.accounts[data.accounts.length - 1].nativeAuth = auth();
    }
    if (command === "antigravity_switch_account") data.accounts.forEach(a => { a.isCurrent = a.id === payload?.accountId; if (a.isCurrent) a.nativeAuth = auth(); });
    if (command === "antigravity_delete_account") data.accounts = data.accounts.filter(a => a.id !== payload?.accountId);
    if (command === "antigravity_refresh_quota") applyQuota();
    if (command.startsWith("antigravity_")) return structuredClone(data);
    return undefined;
  };
}
