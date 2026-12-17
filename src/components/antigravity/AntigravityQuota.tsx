import { useI18n } from "../../i18n/I18nProvider";
import { antigravityText } from "../../i18n/antigravityCopy";
import { geminiQuotaGroups } from "../../utils/antigravityQuota";
import type { AntigravityAccount } from "./types";
import { getUiCopy } from "../accounts/accountCopy";
import { UsageMeter } from "../classic/ClassicUsageMeter";

export function AntigravityQuota({ account }: { account: AntigravityAccount }) {
  const { locale } = useI18n();
  const at = antigravityText(locale);
  const text = getUiCopy(locale);
  const groups = geminiQuotaGroups(account.quota?.groups ?? []);
  if (account.nativeAuth && account.nativeAuth.kind !== "ready") {
    return <div className="antigravityQuota"><span className="antigravityQuotaEmpty">—</span></div>;
  }
  const models = groups.every(group => group.windows.length === 1 && !group.windows[0].label);
  const renderGroup = (group: typeof groups[number], index: number) => <section className="antigravityQuotaGroup" key={`${group.name}-${index}`} aria-label={group.name}>
    {!models && groups.length > 1 && <span className="antigravityQuotaName">{group.name}</span>}
    <div className={`antigravityQuotaWindows${models ? " isModel" : ""}`}>
      {group.windows.map((window, index) => {
        const weekly = window.label === "weekly" || window.label === "1w";
        const label = models ? group.name : window.label === "5h" ? text.fiveHourUsage : weekly ? text.weekUsage : window.label;
        return <UsageMeter key={`${window.label}-${index}`} label={label} windowLabel={weekly ? "1w" : window.label}
          valueMode="remaining" text={text} locale={locale}
          window={window.remainingPercent === null ? null : {
            usedPercent: 100 - window.remainingPercent,
            windowSeconds: weekly ? 604800 : 18000,
            resetAt: window.resetAt,
          }} />;
      })}
    </div>
  </section>;
  const extra = groups.slice(2);
  return <div className="antigravityQuota">
    <div className={`antigravityQuotaPreview${models ? " isModels" : ""}`}>{groups.slice(0, 2).map(renderGroup)}</div>
    {extra.length > 0 && <details className="antigravityMoreQuota" onClick={event => event.stopPropagation()}>
      <summary>
        <svg className="antigravityMoreChevron" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M4.25 2.5 7.75 6l-3.5 3.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        <span>{at("More models")}</span>
        <span className="antigravityMoreCount">{extra.length}</span>
      </summary>
      <div className={`antigravityQuotaExtra${models ? " isModels" : ""}`}>{extra.map(renderGroup)}</div>
    </details>}
    {!groups.length && !account.quotaError && <span className="antigravityQuotaEmpty">—</span>}
    {account.quotaError && <span className="antigravityQuotaError" role="status" title={account.quotaError}>{at(account.quota ? "Refresh failed · cached" : "Quota unavailable")}</span>}
  </div>;
}
