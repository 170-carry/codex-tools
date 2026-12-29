import { useI18n } from "../i18n/I18nProvider";

const warmupModels = [
  "gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-sol", "gpt-6.1-terra",
  "gpt-6-astra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-luna",
];

export function WarmupModelField({
  value,
  disabled,
  onChange,
}: {
  value: string;
  disabled: boolean;
  onChange: (model: string) => void;
}) {
  const { copy } = useI18n();
  const text = copy.settings.accountWarmup;
  return (
    <div className="settingRow settingRowNested">
      <div className="settingMeta">
        <strong>{text.modelLabel}</strong>
        <span className="settingDescription">{text.modelDescription}</span>
      </div>
      <select
        aria-label={text.modelLabel}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.currentTarget.value)}
      >
        {warmupModels.map((model) => (
          <option key={model} value={model}>{model}</option>
        ))}
      </select>
    </div>
  );
}
