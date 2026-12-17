import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  AntigravityAccountTokenUsage,
  AntigravityAccounts,
  AntigravityTokenUsageSnapshot,
} from "./types";

export function useAntigravityAccounts(refreshKey: number) {
  const [data, setData] = useState<AntigravityAccounts>({ accounts: [] });
  const [tokenUsage, setTokenUsage] = useState<AntigravityTokenUsageSnapshot | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const inFlight = useRef(false);
  const mounted = useRef(false);
  const tokenUsageByAccount = useMemo(
    () => new Map<string, AntigravityAccountTokenUsage>((tokenUsage?.accounts ?? []).map(item => [item.accountId, item])),
    [tokenUsage],
  );
  const loadTokenUsage = useCallback(async () => {
    try {
      const snapshot = await invoke<AntigravityTokenUsageSnapshot>("antigravity_get_token_usage");
      if (mounted.current) setTokenUsage(snapshot);
    } catch {
      // Local logs may not exist yet.
    }
  }, []);
  const load = useCallback(async (force = true) => {
    if (inFlight.current) return;
    inFlight.current = true;
    setRefreshing(true);
    try {
      const cached = await invoke<AntigravityAccounts>("antigravity_list_accounts");
      if (mounted.current) setData(cached);
      const tokenTask = loadTokenUsage();
      const next = await invoke<AntigravityAccounts>("antigravity_refresh_quota", { force });
      if (mounted.current) { setData(next); setError(""); }
      await tokenTask;
    } catch (e) {
      if (mounted.current) setError(String(e));
    } finally {
      inFlight.current = false;
      if (mounted.current) setRefreshing(false);
    }
  }, [loadTokenUsage]);
  useEffect(() => {
    mounted.current = true;
    void load(refreshKey > 0);
    const refresh = () => { if (!document.hidden) void load(false); };
    const timer = window.setInterval(refresh, 300000);
    window.addEventListener("focus", refresh);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      mounted.current = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", refresh);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [load, refreshKey]);
  return { data, setData, tokenUsageByAccount, error, setError, busy, setBusy, refreshing, load, loadTokenUsage };
}
