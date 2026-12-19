import { detectionCopy } from "../../i18n/detectionCopy";
import type { ClassicAccountsWorkspace } from "../classic/useClassicAccounts";

export function ModelWarningBadge({ workspace, accountKey }: {
  workspace: ClassicAccountsWorkspace;
  accountKey: string;
}) {
  const warning = workspace.warnings.get(accountKey);
  if (!warning) return null;
  const { locale, detection } = workspace;
  const title = [
    `${detection.model} → ${warning.candidate}`,
    `${(warning.probability * 100).toFixed(1)}%`,
    new Date(warning.checkedAt * 1000).toLocaleString(locale),
  ].join(" · ");
  return <span className="modelWarningBadge" title={title}>{detectionCopy[locale].suspected}</span>;
}
