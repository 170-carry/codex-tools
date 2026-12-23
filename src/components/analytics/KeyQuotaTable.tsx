import { useI18n } from "../../i18n/I18nProvider";
import type { ApiProxyKey, ApiProxyKeyQuota } from "../../types/app";
import { formatApiProxyKeyLogTime } from "../proxy/keyPolicy";
import { formatUsageKeySeriesLabel } from "../proxy/usageFormat";

export function KeyQuotaTable({ keys, rows }: {
  keys: Pick<ApiProxyKey, "id" | "label">[];
  rows: ApiProxyKeyQuota[];
}) {
  const { copy, locale } = useI18n();
  const text = copy.apiProxy;
  const names = new Map(keys.map(({ id, label }) => [id, formatUsageKeySeriesLabel(label, id)]));
  const name = (row: ApiProxyKeyQuota) => names.get(row.keyId) ?? row.keyId.slice(0, 8);
  const sorted = [...rows].sort((a, b) =>
    name(a).localeCompare(name(b), locale) || a.accountLabel.localeCompare(b.accountLabel, locale),
  );
  const percent = new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 2 });
  function quota(value: number | null) {
    if (value === null) return <span>{text.keyQuotaMissing}</span>;
    return (
      <div className="keyQuotaAmount">
        <strong>{value > 0 && value < 0.01 ? "<" + percent.format(0.0001) : percent.format(value / 100)}</strong>
        <div aria-hidden="true"><i style={{ width: value + "%" }} /></div>
      </div>
    );
  }

  return (
    <section className="analyticsBlock keyQuotaBlock">
      <h3>{text.keyQuota}</h3>
      <p>{text.keyQuotaWindow}</p>
      {sorted.length ? (
        <div className="keyQuotaScroll">
          <table aria-label={text.keyQuota}>
            <thead><tr>
              <th scope="col">Key</th>
              <th scope="col">{text.keyQuotaAccount}</th>
              <th scope="col">5h</th>
              <th scope="col">{text.keyWeek}</th>
              <th scope="col">{text.keyQuotaSnapshot}</th>
            </tr></thead>
            <tbody>
              {sorted.map((row, index) => (
                <tr key={row.keyId + "-" + index}>
                  <th scope="row">{name(row)}</th>
                  <td>{row.accountLabel}{row.historical && <small>{text.keyQuotaHistory}</small>}</td>
                  <td>{quota(row.fiveHour)}</td>
                  <td>{quota(row.oneWeek)}</td>
                  <td>{formatApiProxyKeyLogTime(locale, row.fetchedAt)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : <p>{text.keyQuotaEmpty}</p>}
      <p>{text.keyQuotaHelp}</p>
    </section>
  );
}
