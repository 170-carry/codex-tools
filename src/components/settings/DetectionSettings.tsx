import { detectionCopy } from "../../i18n/detectionCopy";
import type { ModelDetectionSettings } from "../../types/app";
import { EditorMultiSelect } from "../EditorMultiSelect";
import { SwitchField } from "../SwitchField";
import type { SettingsWorkspace } from "./useSettingsWorkspace";

// Models shared by Codex Tools and the bundled Dubias reference bank.
const models = [
  "gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-sol", "gpt-6.1-terra",
  "gpt-6-astra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-sol", "gpt-5.6-terra",
  "gpt-5.6-luna", "gpt-5.5", "gpt-5.4",
];

export function DetectionSettings({ workspace }: { workspace: SettingsWorkspace }) {
  const {
    locale, copy, settings, savingSettings, onUpdateSettings, warmupAccounts,
    detectingAccountId, detectAccountModel,
  } = workspace;
  const t = detectionCopy[locale];
  const config = settings.modelDetection;
  const update = (patch: Partial<ModelDetectionSettings>) =>
    onUpdateSettings({ modelDetection: { ...config, ...patch } });
  const fields = [
    { label: t.model, value: config.model, options: models.map((id) => ({ id, label: id })),
      change: (model: string) => update({ model }) },
    { label: t.interval, value: String(config.intervalHours),
      options: [1, 3, 6, 12, 24, 48, 72, 168].map((n) => ({ id: String(n), label: `${n} ${t.hours}` })),
      change: (hours: string) => update({ intervalHours: Number(hours) }) },
    { label: t.threshold, value: String(config.minConfidence),
      options: [70, 80, 85, 90, 95, 99].map((n) => ({ id: String(n), label: `${n}%` })),
      change: (value: string) => update({ minConfidence: Number(value) }) },
  ];
  const formatDate = (time: number) => new Date(time * 1000).toLocaleString(locale, {
    month: "short", day: "numeric", hour: "2-digit", minute: "2-digit",
  });

  return (
    <div className="settingsGroup">
      <SwitchField
        checked={config.enabled}
        onChange={(enabled) => update({ enabled })}
        label={t.auto}
        checkedText={copy.settings.accountWarmup.checkedText}
        uncheckedText={copy.settings.accountWarmup.uncheckedText}
        disabled={savingSettings}
      />
      <div className="detectionFields">
        {fields.map(({ label, value, options, change }) => (
          <label key={label}>
            <span>{label}</span>
            <EditorMultiSelect options={options} value={value} ariaLabel={label}
              onChange={change} disabled={savingSettings || Boolean(detectingAccountId)} />
          </label>
        ))}
      </div>
      <div className="detectionHint">
        <span>{t.hint}</span>
        <span>{t.rule}</span>
      </div>
      <div className="detectionAccounts">
        {!warmupAccounts.length && <span className="settingValueMuted">{t.empty}</span>}
        {warmupAccounts.map((account) => {
          const { id, label } = account;
          const selected = config.accountIds.includes(id);
          const running = detectingAccountId === id;
          const last = settings.modelDetectionResults[id];
          const result = last?.model === config.model ? last : null;
          const warning = result?.warning;
          const previous = warning && result.checkedAt !== warning.checkedAt;
          return (
            <div key={id} className="detectionAccount">
              <label>
                <input type="checkbox" checked={selected} disabled={savingSettings}
                  onChange={() => update({ accountIds: selected
                    ? config.accountIds.filter((key) => key !== id)
                    : [...config.accountIds, id] })} />
                <span>{label}</span>
              </label>
              <div className="detectionOutcome" aria-live="polite">
                {running ? t.running : result ? (
                  <>
                    <span className={result.status === "suspected" ? "modelWarningBadge" : ""}>{t[result.status]}</span>
                    {result.candidate && result.probability !== null &&
                      <span>{result.candidate} · {(result.probability * 100).toFixed(1)}%</span>}
                    <time>{formatDate(result.checkedAt)}</time>
                    {previous && <span className="modelWarningBadge">{t.prior} · {formatDate(warning.checkedAt)}</span>}
                  </>
                ) : t.never}
              </div>
              <button type="button" className="rowSwitchButton"
                disabled={savingSettings || Boolean(detectingAccountId)}
                onClick={() => void detectAccountModel(id)}>{t.now}</button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
