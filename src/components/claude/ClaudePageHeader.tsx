import { claudeText } from "../../i18n/claudeCopy";
import type { ClaudeAccount } from "./types";
import { useI18n } from "../../i18n/I18nProvider";
import { AccountOverview } from "../ui/AccountOverview";
export function ClaudePageHeader({ accounts }: { accounts: ClaudeAccount[] }) {
  const { locale } = useI18n(); const ct = claudeText(locale);
  return <AccountOverview label={ct("Account overview")} metrics={[
    { label: ct("Accounts"), value: accounts.length },
    { label: ct("In use"), value: accounts.filter(a => a.isCurrent).length },
    { label: ct("Needs attention"), value: accounts.filter(a => a.sync?.needsAuth).length },
  ]} />;
}
export function ClaudeEmptyState({ filtered, onAdd }: { filtered: boolean; onAdd: () => void }) {
  const { locale } = useI18n(); const ct = claudeText(locale);
  return <div className="emptyState accountEmptyState"><h3>{filtered ? (ct("No matching accounts")) : (ct("Add your first Claude account"))}</h3><p>{filtered ? (ct("Try a different name or email.")) : (ct("Authorize an account or import your desktop login to view usage here."))}</p>{!filtered && <button className="primary" onClick={onAdd}>{ct("Add account")}</button>}</div>;
}
