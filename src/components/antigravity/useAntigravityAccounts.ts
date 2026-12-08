import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AntigravityAccounts } from "./types";

export function useAntigravityAccounts(refreshKey: number) {
  const [data, setData] = useState<AntigravityAccounts>({ accounts: [] });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const inFlight = useRef(false);
  const mounted = useRef(false);
  const load = useCallback(async (force = true) => {
    if (inFlight.current) return;
    inFlight.current = true;
    setRefreshing(true);
    try {
      const cached = await invoke<AntigravityAccounts>("antigravity_list_accounts");
      if (mounted.current) setData(cached);
      const next = await invoke<AntigravityAccounts>("antigravity_refresh_quota", { force });
      if (mounted.current) { setData(next); setError(""); }
    } catch (e) {
      if (mounted.current) setError(String(e));
    } finally {
      inFlight.current = false;
      if (mounted.current) setRefreshing(false);
    }
  }, []);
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
  return { data, setData, error, setError, busy, setBusy, refreshing, load };
}
