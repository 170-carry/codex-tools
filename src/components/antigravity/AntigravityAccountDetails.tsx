import { useI18n } from "../../i18n/I18nProvider";
import { antigravityText } from "../../i18n/antigravityCopy";
import { getUiCopy } from "../accounts/accountCopy";
import { Inspector } from "../ui/Inspector";
import { formatTokenCount } from "../../utils/usage";
import { formatFullDate } from "../../utils/dateFormatting";
import {
  formatLastActive,
  formatTps,
  getAccountStatsCopy,
} from "../classic/accountTokenStats";
import type { AntigravityAccount, AntigravityAccountTokenUsage } from "./types";

export function AntigravityAccountDetails({
  account,
  usage,
  onClose,
}: {
  account: AntigravityAccount;
  usage: AntigravityAccountTokenUsage | undefined;
  onClose: () => void;
}) {
  const { locale } = useI18n();
  const at = antigravityText(locale);
  const text = getUiCopy(locale);
  const statsCopy = getAccountStatsCopy(locale);
  const windows = [
    { label: statsCopy.last24h, value: usage?.last24h.totalTokens },
    { label: statsCopy.last7d, value: usage?.last7d.totalTokens },
    { label: statsCopy.last30d, value: usage?.last30d.totalTokens },
  ];

  return (
    <Inspector title={account.label} onClose={onClose}>
      <aside className="accountDetailPanel" aria-label={text.detailsTitle}>
        {account.label !== account.email && (
          <p className="antigravityDetailEmail">{account.email}</p>
        )}
        <section className="detailCard accountTokenCard">
          <div className="detailCardTitle">
            <h3>{statsCopy.tokenCardTitle}</h3>
          </div>
          {usage ? (
            <>
              <div className="accountTokenWindows">
                {windows.map((item) => (
                  <span key={item.label}>
                    <em>{item.label}</em>
                    <b>{formatTokenCount(item.value ?? 0, locale)}</b>
                  </span>
                ))}
              </div>
              <div className="accountTpsRow">
                <div className="accountTpsHero">
                  <em>{statsCopy.avgTps}</em>
                  <strong>
                    {formatTps(usage.outputTps24h, locale)}
                    <small>tok/s</small>
                  </strong>
                </div>
                <dl className="accountTpsFacts">
                  <div>
                    <dt>{statsCopy.latestTps}</dt>
                    <dd>{formatTps(usage.latestOutputTps, locale)}</dd>
                  </div>
                  <div>
                    <dt>{statsCopy.tps7d}</dt>
                    <dd>{formatTps(usage.outputTps7d, locale)}</dd>
                  </div>
                  <div>
                    <dt>{statsCopy.responses}</dt>
                    <dd>{usage.responseCount24h}</dd>
                  </div>
                  <div>
                    <dt>{statsCopy.lastActive}</dt>
                    <dd
                      title={
                        usage.lastActiveAt
                          ? formatFullDate(usage.lastActiveAt, locale, text.emptyValue)
                          : undefined
                      }
                    >
                      {formatLastActive(usage.lastActiveAt, locale, statsCopy)}
                    </dd>
                  </div>
                </dl>
              </div>
            </>
          ) : (
            <p className="accountTokenEmpty">{at("No local Antigravity usage recorded yet")}</p>
          )}
        </section>
      </aside>
    </Inspector>
  );
}
