import { useI18n } from "../../i18n/I18nProvider";
import { claudeText } from "../../i18n/claudeCopy";
import { getUiCopy } from "../accounts/accountCopy";
import type { AntigravityAccount, AntigravityAccountTokenUsage } from "./types";
import { AntigravityQuota } from "./AntigravityQuota";
import { AccountListRow } from "../ui/AccountListRow";
import { ActionMenu } from "../ui/ActionMenu";
import { uiCopy } from "../../i18n/uiCopy";
import { antigravityText } from "../../i18n/antigravityCopy";
import { nativeAuthLabel, verifiedCurrentAccount } from "../../utils/antigravityQuota";
import { formatTokenCount } from "../../utils/usage";
import { formatTps, getAccountStatsCopy } from "../classic/accountTokenStats";

export function AntigravityAccountRow({ account, usage, busy, exporting = false, selected = false, onInspect, onSwitch, onExport, onDelete }: {
  account: AntigravityAccount;
  usage?: AntigravityAccountTokenUsage;
  busy: boolean;
  exporting?: boolean;
  selected?: boolean;
  onInspect: () => void;
  onSwitch: () => void;
  onExport: () => void;
  onDelete: () => void;
}) {
  const { locale } = useI18n();
  const ct = claudeText(locale);
  const text = getUiCopy(locale);
  const ui = uiCopy(locale);
  const at = antigravityText(locale);
  const statsCopy = getAccountStatsCopy(locale);
  const current = verifiedCurrentAccount(account);
  const unavailable = account.nativeAuth && account.nativeAuth.kind !== "ready";
  const status = unavailable ? "issue" : current ? "using" : "available";
  const stateLabel = unavailable ? at(nativeAuthLabel(account.nativeAuth!.kind)) : current ? text.statusUsing : account.isCurrent ? at("Login unverified") : ct("Saved");
  const tps = usage?.outputTps24h ?? null;
  return <AccountListRow className="antigravityAccountRow" current={current} selected={selected} status={status} onInspect={onInspect}>
    <div className="accountIdentityCell"><div className="accountTitleLine"><button type="button" className="accountNameButton" title={account.email} onClick={event => { event.stopPropagation(); onInspect(); }}>{account.label}</button></div>
      <div className="accountStateLine">
        <span className={`statusText status-${status}`} title={account.nativeAuth?.message ?? undefined}><span className="statusDot" />{stateLabel}</span>
        <span className="accountRowMetrics">
          <span title={statsCopy.tokenTitle(formatTokenCount(usage?.last7d.totalTokens ?? 0, locale), formatTokenCount(usage?.last30d.totalTokens ?? 0, locale))}>
            <span>24h</span><b>{formatTokenCount(usage?.last24h.totalTokens, locale)}</b>
          </span>
          <span title={statsCopy.tpsTitle(formatTps(tps, locale), formatTps(usage?.latestOutputTps, locale), formatTps(usage?.outputTps7d, locale))}>
            <span>{statsCopy.tps}</span><b>{tps === null ? "—" : `${formatTps(tps, locale)} tok/s`}</b>
          </span>
        </span>
        {account.label !== account.email && <span className="accountSource">{account.email}</span>}
      </div>
    </div>
    <AntigravityQuota account={account} />
    <div className="rowActions" onClick={event => event.stopPropagation()}><button type="button" className="rowSwitchButton" disabled={busy || current} onClick={onSwitch}>{current ? text.statusUsing : text.switchAccount}</button>
      <ActionMenu label={`${account.label} · ${ui.more}`} disabled={busy} items={[
        { label: ui.details, action: onInspect },
        { label: at("Export account"), disabled: busy || exporting, action: onExport },
        { label: ct("Delete"), danger: true, disabled: busy, action: onDelete },
      ]} />
    </div>
  </AccountListRow>;
}
