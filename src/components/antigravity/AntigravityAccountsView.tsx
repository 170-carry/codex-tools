import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n/I18nProvider";
import { antigravityText } from "../../i18n/antigravityCopy";
import { claudeText } from "../../i18n/claudeCopy";
import { PageFrame } from "../ui/PageFrame";
import { Presence } from "../ui/Presence";
import { SearchField } from "../ui/SearchField";
import { AccountsWorkspace } from "../ui/AccountsWorkspace";
import { AccountOverview } from "../ui/AccountOverview";
import { UtilityDialog } from "../workspace/UtilityDialog";
import { AntigravityAccountRow } from "./AntigravityAccountRow";
import { AntigravityWarmupDialog } from "./AntigravityWarmupDialog";
import { AntigravityAccountDetails } from "./AntigravityAccountDetails";
import { AntigravityImportDialog } from "./AntigravityImportDialog";
import { useAntigravityAccounts } from "./useAntigravityAccounts";
import type { AntigravityAccount, AntigravityAccounts } from "./types";
import "../../styles/antigravity.css";
import { nativeAuthLabel, verifiedCurrentAccount } from "../../utils/antigravityQuota";

export function AntigravityAccountsView({ refreshKey }: { refreshKey: number }) {
  const { locale } = useI18n();
  const at = antigravityText(locale);
  const ct = claudeText(locale);
  const { data, setData, tokenUsageByAccount, error, setError, busy, setBusy, refreshing, load, loadTokenUsage } = useAntigravityAccounts(refreshKey);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const selectedAccount = data.accounts.find(a => a.id === selectedId) ?? null;
  const [query, setQuery] = useState("");
  const [warmup, setWarmup] = useState(false);
  const [adding, setAdding] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [deleting, setDeleting] = useState<AntigravityAccount | null>(null);
  const [notice, setNotice] = useState("");
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey || warmup || adding || deleting || busy) return;
      const key = event.key.toLowerCase();
      if (key === "n") { event.preventDefault(); setAdding(true); }
      if (key === "r") { event.preventDefault(); void load(); }
      if (key === "f") { event.preventDefault(); document.querySelector<HTMLInputElement>("[data-antigravity-search]")?.focus(); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [adding, deleting, busy, load, warmup]);

  const run = async (command: string, accountId: string) => {
    setBusy(true); setError(""); setNotice("");
    try {
      const next = await invoke<AntigravityAccounts>(command, { accountId });
      setData(next);
      if (command === "antigravity_switch_account") {
        const selected = next.accounts.find(account => account.id === accountId);
        if (selected && verifiedCurrentAccount(selected)) setNotice(at("Antigravity restarted with the selected account."));
        else setError(at(nativeAuthLabel(selected?.nativeAuth?.kind ?? "unverified")));
        void loadTokenUsage();
      }
      if (command === "antigravity_delete_account") {
        setDeleting(null);
        if (selectedId === accountId) setSelectedId(null);
      }
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const exportAccounts = async (accountId?: string) => {
    setExporting(true); setError(""); setNotice("");
    try {
      const savedPath = await invoke<string | null>("antigravity_export_accounts", { accountId: accountId ?? null });
      if (savedPath) setNotice(`${at("Accounts exported")} · ${savedPath}`);
    } catch (e) { setError(String(e)); }
    finally { setExporting(false); }
  };
  const accounts = data.accounts.filter(a => `${a.label} ${a.email}`.toLowerCase().includes(query.toLowerCase()));
  return <PageFrame kind="list" className="accountsPage antigravityAccountsView">
    <AccountsWorkspace busy={busy || refreshing} summary={<AccountOverview label={ct("Account overview")} metrics={[
      { label: ct("Accounts"), value: data.accounts.length },
      { label: ct("In use"), value: data.accounts.filter(verifiedCurrentAccount).length },
    ]} />} inspector={selectedAccount ? <AntigravityAccountDetails account={selectedAccount} usage={tokenUsageByAccount.get(selectedAccount.id)} onClose={() => setSelectedId(null)} /> : undefined}>
    <section className="accountListPanel">
      <header className="accountToolbar"><SearchField className="accountSearch" data-antigravity-search value={query} onValueChange={setQuery} aria-label={at("Search Antigravity accounts")} placeholder={ct("Search accounts / email")} />
        <div className="accountToolbarActions">
          <button type="button" className="ghost" onClick={() => setWarmup(true)}>{at("Scheduled warm-up")}</button>
          <button type="button" className="ghost" disabled={busy || exporting || !data.accounts.length} onClick={() => void exportAccounts()}>{exporting ? at("Exporting…") : at("Export all")}</button>
          <button type="button" className="ghost" disabled={refreshing} onClick={() => void load()}>{refreshing ? ct("Refreshing…") : ct("Refresh all")}</button>
          <button className="primary" type="button" disabled={busy} onClick={() => setAdding(true)}>＋ {ct("Add account")}</button>
        </div>
      </header>
      {error && <p role="alert" className="uiFormMessage isError">{error}</p>}
      {notice && <p role="status" className="uiInlineNotice">{notice}</p>}
      <div className="accountRows">
        {accounts.map(account => <AntigravityAccountRow key={account.id} account={account} usage={tokenUsageByAccount.get(account.id)} busy={busy} exporting={exporting} selected={selectedId === account.id} onInspect={() => setSelectedId(account.id)} onSwitch={() => void run("antigravity_switch_account", account.id)} onExport={() => void exportAccounts(account.id)} onDelete={() => setDeleting(account)} />)}
      </div>
      {!accounts.length && <div className="emptyState accountEmptyState"><h3>{data.accounts.length ? ct("No matching accounts") : at("Add your first Antigravity account")}</h3>{!data.accounts.length && <button type="button" className="primary" disabled={busy} onClick={() => setAdding(true)}>{ct("Add account")}</button>}</div>}
    </section>
    </AccountsWorkspace>
    <Presence present={warmup}>{warmup && <AntigravityWarmupDialog onClose={() => setWarmup(false)} />}</Presence>
    <Presence present={adding}>{adding && <AntigravityImportDialog onClose={() => setAdding(false)} onSaved={next => { setData(next); setAdding(false); void load(false); }} />}</Presence>
    <Presence present={!!deleting}>{deleting && <UtilityDialog role="alertdialog" title={ct("Delete saved account?")} description={deleting.label} closeLabel={ct("Close")} onClose={() => setDeleting(null)} dismissible={!busy} showClose={false}
      actions={<><button type="button" className="ghost" disabled={busy} onClick={() => setDeleting(null)}>{ct("Cancel")}</button><button type="button" className="danger" disabled={busy} onClick={() => void run("antigravity_delete_account", deleting.id)}>{ct("Delete")}</button></>}>
      <p>{ct("This removes it from the account list. Current logins and local workspaces are kept.")}</p>
    </UtilityDialog>}</Presence>
  </PageFrame>;
}
