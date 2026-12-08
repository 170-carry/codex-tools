import { useI18n } from "../../i18n/I18nProvider";
import { claudeText } from "../../i18n/claudeCopy";
import { getUiCopy } from "../accounts/accountCopy";
import type { AntigravityAccount } from "./types";
import { AntigravityQuota } from "./AntigravityQuota";
import { AccountListRow } from "../ui/AccountListRow";
import { ActionMenu } from "../ui/ActionMenu";
import { uiCopy } from "../../i18n/uiCopy";
import { antigravityText } from "../../i18n/antigravityCopy";
import { nativeAuthLabel, verifiedCurrentAccount } from "../../utils/antigravityQuota";

export function AntigravityAccountRow({ account, busy, onSwitch, onDelete }: {
  account: AntigravityAccount;
  busy: boolean;
  onSwitch: () => void;
  onDelete: () => void;
}) {
  const { locale } = useI18n();
  const ct = claudeText(locale);
  const text = getUiCopy(locale);
  const ui = uiCopy(locale);
  const at = antigravityText(locale);
  const current = verifiedCurrentAccount(account);
  const unavailable = account.nativeAuth && account.nativeAuth.kind !== "ready";
  const status = unavailable ? "issue" : current ? "using" : "available";
  const stateLabel = unavailable ? at(nativeAuthLabel(account.nativeAuth!.kind)) : current ? text.statusUsing : account.isCurrent ? at("Login unverified") : ct("Saved");
  return <AccountListRow className="antigravityAccountRow" current={current} status={status}>
    <div className="accountIdentityCell"><div className="accountTitleLine"><strong className="accountName">{account.label}</strong></div>
      <div className="accountStateLine"><span className={`statusText status-${status}`} title={account.nativeAuth?.message ?? undefined}><span className="statusDot" />{stateLabel}</span>{account.label !== account.email && <span className="accountSource">{account.email}</span>}</div>
    </div>
    <AntigravityQuota account={account} />
    <div className="rowActions"><button type="button" className="rowSwitchButton" disabled={busy || current} onClick={onSwitch}>{current ? text.statusUsing : text.switchAccount}</button>
      <ActionMenu label={`${account.label} · ${ui.more}`} disabled={busy} items={[{ label: ct("Delete"), danger: true, disabled: busy, action: onDelete }]} />
    </div>
  </AccountListRow>;
}
