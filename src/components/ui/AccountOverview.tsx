export function AccountOverview({ label, metrics }: {
  label: string;
  metrics: { label: string; value: number }[];
}) {
  return <div className="accountListLeading">
    <section className="metaStrip" aria-label={label}>
      {metrics.map(metric => <article className="metaPill" key={metric.label}>
        <span className="metricCopy"><span>{metric.label}</span><strong>{metric.value}</strong></span>
      </article>)}
    </section>
  </div>;
}
