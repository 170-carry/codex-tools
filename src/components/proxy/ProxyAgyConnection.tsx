import { agyCopy } from "../../i18n/agyCopy";

export function ProxyAgyConnection({
  locale,
  installed,
}: {
  locale: string;
  installed: boolean;
}) {
  const copy = agyCopy(locale);
  return (
    <details className="proxyClientDisclosure">
      <summary>
        {copy.title}
        <span>{installed ? copy.installed : copy.missing}</span>
      </summary>
      <p className="proxyCatalogHint">{installed ? copy.hint : copy.setup}</p>
    </details>
  );
}
